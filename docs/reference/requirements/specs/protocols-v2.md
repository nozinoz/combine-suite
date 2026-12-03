# Combine Pro 2 and Harvesta 2: communication protocols (bench gate item 3)

Draft, 15 Nov 2026, revised the same day for the independent review ([bench-gate-review.md](bench-gate-review.md); fixes listed at the end). A document only: no code changed, nothing run, nothing committed. Written for the main chat (V2.0 REQ), which owns the bench gate (ROADMAP.md, "Main chat and the bench gate", item 3). Names as in [NAMES-v2.md](../NAMES-v2.md).

**What this is.** One place for every message that crosses a boundary in Combine Pro 2: who talks to whom, over what, in what shape, with what promises about order and time, how it is versioned, and what happens when it goes wrong. Most of it was decided or proposed in pieces in other documents. This spec collects the pieces, gives them concrete shapes, and says plainly which parts are decided and which are not.

**Marks.** The same words are used in [technology-choices.md](technology-choices.md) (review F9, F21).
- **Decided** = the user's decision, or a result accepted by the user or by V2.0 REQ (the main chat), with the source named. A spec saying so is not enough.
- **Agreed direction** = the plan points this way, but a named condition must close first (for example "CLAP, if E1 closes").
- **Proposed** = written in an earlier spec or here, not yet accepted by the user or the main chat, or not yet confirmed by Dev. Everything in a Rust-like type block is proposed unless the line says otherwise. Field names are illustrative; the shape is what matters.
- **Team decision** = the review (bench-gate-review.md section 3) says the team may decide it. Written here as proposed; the main chat records the decision and tells the user.
- **Open** = needs an answer. Collected in section 9.
- **Open: user decision** = only the user can answer (review section 3, U1 to U5). The options and a recommendation are given where the question arises. All five (U1 to U5) were decided by the user on 16 Nov (ROADMAP decisions register, 16 Nov: "Bench-gate user decisions 1 to 3", decision 4 and decision 5); each is marked "decided 16 Nov (user)" below.

**How a row becomes decided.** The main chat accepts it (for team decisions) or the user answers it (for user decisions), and the decisions register in ROADMAP.md names it. Until then it stays proposed or open.

**Sources (short names used below).**

| Short name | File |
|---|---|
| ROADMAP | [ROADMAP.md](../ROADMAP.md) |
| TS | [TECH-STRATEGY.md](../TECH-STRATEGY.md) (section 2: the five backbone rules, accepted by the user 13 Nov) |
| ARCH | [ARCHITECTURE-platform.md](../ARCHITECTURE-platform.md) |
| MOD | [MODULES-v2.md](../MODULES-v2.md) |
| NAMES | [NAMES-v2.md](../NAMES-v2.md) |
| S1 | [stage1-engine-and-api.md](stage1-engine-and-api.md) (proposals, reviewed) |
| S1R | [stage1-review.md](stage1-review.md) (answers to D1 to D12, stage 1a/1b/1c) |
| EXP | [experiments-results.md](experiments-results.md) (E1, E2) |
| K1 | [script-host-k1-results.md](script-host-k1-results.md) |
| CR | [crate-record.md](crate-record.md) |
| TR | [trellis-v1.md](trellis-v1.md) |
| API | [../../research/v2/api-and-mcp-design.md](../../research/v2/api-and-mcp-design.md) |
| BL2, BL3 | [BACKLOG-v2.md](../BACKLOG-v2.md), [BACKLOG-v3.md](../BACKLOG-v3.md) |

---

## 0. The protocols on one page

The five backbone rules (TS section 2, **decided** 13 Nov) are the frame:

1. One state, changed only by commands.
2. One timeline, with every event time-stamped.
3. A block graph with delay compensation.
4. Message boundaries between parts.
5. One stream-input block.

| # | Protocol | Parties | Transport in v2 | Status |
|---|---|---|---|---|
| P1 | Commands and the timeline | Any client to the dispatcher; dispatcher to the audio thread | In process: dispatcher function, then a lock-free queue (`rtrb`-style ring) | Rule decided (TS). Envelope, scheduler, epoch: proposed (S1 5.4, 6.2). E2 provisional pass on the mini PC only (EXP) |
| P2 | Engine to screens | Audio thread to host replica; host to every reader (screen, Console, tests) | In process: triple buffer snapshot, then per-reader view; events through `watch` | Snapshot pattern exists today (S1 5.2). Fan-out to several readers: proposed (S1R D2) |
| P3 | Block contract | Engine (host) and each block (effect, instrument, deck type) | Our own blocks in process as CLAP via clack-host; outside plug-ins (CLAP, VST3 through an adapter) in a worker process | CLAP as our format, VST3 by adapter: **agreed direction**, conditional on E1 closing (ROADMAP stage 5 "CLAP-compatible if E1 passes"; MOD lines 345 and 397 "Dev to confirm"; BL2 V2-073). clack-host: E1 partial pass, Surge XT hosted (EXP addendum). Parameter delivery rule: proposed (4.4a) |
| P4 | Script host API | Each script, the script host thread, the dispatcher | In process: channels between the script thread and the host | Luau via mlua decided (K1, V2-087, M6). API shape: built and tested as K1, not yet accepted |
| P5 | Combine API doors and Combine Assist (MCP) | Local programs, the Console, Combine Assist, the engine | Stage 1: in process only. Stage 2: named pipe and localhost WebSocket, JSON-RPC 2.0. MCP over stdio from the same exe | Proposed (API, S1 7, BL2 V2-090, V2-093) |
| P6 | Library and track-record formats | Crate's library service, Harvesta, modules, importers and exporters | Messages to one library service thread; SQLite file (WAL); JSON file form | SQLite decided (CR D1; storage spike accepted). BLAKE3 payload hash decided (V2.0 REQ's T4 decisions, CR line 972 onwards; the user's Q8 answer, ROADMAP decisions register 15 Nov). Record model: proposed (CR) |
| P7 | Combine Link | Laptops in a session (v3) | Reserved. Not built in v2 | Only constraints here |
| P8 | Shared, versioned files | Every Harvesta version, the suite's tools, skin and mapping authors | Files on disk (JSON plus assets), one common header | The rule is **decided** (the user, 15 Nov, ROADMAP "Locked" item 4). File shapes: proposed (section 7A). What "every Harvesta version reads" covers: **decided 16 Nov (user)**: forward only, 2.x reads 1.x files and 1.x does not read 2.x files (U2, 7A.7) |

**Where the time, ids and errors live.** All shared types are in the `combine-api` crate (S1 4.1, proposed): command envelope, time types, ids, scopes, error codes, manifest structures, API version. It depends on `serde` only. Section 1 gives those shared types once; the protocol sections refer to them.

---

## 1. Shared types (in `combine-api`)

### 1.1 Time

```rust
/// Decided in principle (TS rule 2): every event has a time in samples and in beats.
/// Proposed shape (S1 6.2; S1R D7: frames plus epoch, clock domain named in the type).
pub struct ClockDomain(pub u16);          // 0 = the main sound card. Stage 10 may add a second.
pub struct Epoch(pub u32);                // +1 each time the sound card is reopened.
pub struct Frame(pub u64);                // output samples since the run began; continues across reopen.

pub struct EngineTime {
    pub domain: ClockDomain,
    pub epoch: Epoch,
    pub frame: Frame,
}

pub struct Beats(pub i64);                // ticks of 1/960 beat (TR 2.2 uses 1/960 for lanes; proposed to use it everywhere).

pub enum When {
    Now,                                  // start of the next audio block (S1 5.4)
    AtFrame(EngineTime),                  // exact sample
    AtBeat { beats: Beats },              // on the engine timeline (Master Clock tempo map)
    Next { boundary: Boundary, offset_beats: Option<Beats> }, // next beat, bar, phrase; "in N beats"
}

pub enum Boundary { Beat, Bar, Phrase }

pub enum LatePolicy { ApplyLate, Drop, Refuse }   // S1 5.4: default for musical actions is Drop

pub struct Deadline { pub latest: EngineTime, pub policy: LatePolicy }
```

Wall time (UTC milliseconds) is carried only for logs and the audit trail, never for scheduling.

**Device time** (proposed; review F18). A controller event's own time stamp.

```rust
/// Microseconds on the Windows performance counter (QueryPerformanceCounter), the one clock
/// every input thread can read cheaply. MIDI and HID stamps from a driver's own clock are
/// converted to this clock on the controller thread, before the command is built.
pub struct DeviceTime { pub qpc_us: u64 }
```

The host converts `DeviceTime` to `EngineTime` with a mapping it refreshes each audio callback: the callback's performance-counter reading paired with the frame it will play. The mapping is linear between refreshes. A stamp older than the current block is treated as "now" with its lateness recorded, so a late event is never placed in the past.

**Tempo map shape** (addendum L14, folded in). The tempo map is a list of segments, each a step or a ramp. Stage 1 holds one step, but the type does not assume steps only, so the master tempo Glide can add ramps later.

**Repeatability** (addendum L15, folded in; limited by review F16). Our own engine and our own blocks never read the wall clock in the audio path, and their randomness is seeded from the run. Outside plug-ins cannot promise this (Surge XT's reload did not match its own render, EXP addendum item 4), so each block declares `repeatable` (section 4.4) and the "a captured set replays identically" gate covers repeatable blocks only.

### 1.2 Ids and sources

```rust
pub struct ClientId(pub u32);             // one per client connection or in-process client
pub struct UserId(pub u32);               // a constant in v2 (O16, decided; addendum L2)
pub struct MachineId(pub u32);            // the origin laptop; a constant in v2 (O16, decided; addendum L18)
pub enum SourceClass { Hand, Trellis, Script, OtherClient, Assistant }  // priority order, API 1.8 and MOD "Scripting"
pub struct ControlId(pub u32);            // stable id of a physical or screen control (addendum L15)
pub struct Seq(pub u64);                  // set by the dispatcher, one global order (S1 5.3)
pub struct UndoGroup(pub u64);            // field present from stage 1, unused until undo is built (S1 5.4)
pub struct JobId(pub u64);
pub struct Uid(pub [u8; 16]);             // record ids: 128 bits, time-ordered (CR 2.1)
pub struct Hash32(pub [u8; 32]);          // BLAKE3 (CR 2.2)
```

The priority order "hand, then Trellis, then script, then other client, then assistant" is **decided** for hand, Trellis and script (MOD lines 566 and 724; TR 3.4 "hand, then overlay, then panel") and **proposed** for the rest (API 1.8).

**The class follows where the input came from** (proposed, team decision; review F5). A controller mapping script only translates the hand's input, so the commands it sends carry `SourceClass::Hand`, the hand's `ControlId` and the device time stamp. Only an event script (beat, bar, load, cue reached), an action cue or a user macro sends `SourceClass::Script`. Otherwise every mapped controller would lose to Trellis, which inverts "your hand wins".

**Where priority is applied** (proposed; review F5). Priority is per-control ownership inside the engine, as Trellis specifies (TR line 199, task T6): each control has one owner at a time, and a lower class cannot take a control a higher class holds. `Seq` only orders commands that the ownership check has let through. A command that loses the check is dropped with `DropReason::NotOwner` and an outcome event, never silently.

### 1.3 Results and errors

```rust
pub enum Ack {
    Accepted { seq: Seq },                                // passed checks, queued
    Refused { code: ErrorCode, reason: String },          // never reached the engine
}

pub enum Outcome {                                        // later, as an event
    Applied { seq: Seq, at: EngineTime },
    AppliedLate { seq: Seq, at: EngineTime, late_by_frames: u32 },
    Dropped { seq: Seq, why: DropReason },
}

/// One error list for every protocol (review F17). Library errors are part of it; there is no separate LibError.
pub enum ErrorCode {
    // commands and state (P1, P2)
    UnknownCommand, UnknownPath, BadParameter, OutOfRange, WrongType,
    StaleEpoch, TooLate, RateLimited, NotPermitted /* scope */, GigLocked, NotOwner,
    VersionMismatch, Busy, Internal,
    // library (P6)
    NotFound, Conflict, ReadOnly, LibraryTooNew, PerformanceMode,
    // shared files (P8)
    FormatTooNew, BadFile,
}
pub enum DropReason {
    Deadline,
    StaleEpoch,       // only commands at an absolute frame of an old epoch (2.5, review F14)
    Superseded,       // latest-value-wins, same target, same source, same block (2.5)
    NotOwner,         // a higher class owns the control (1.2)
    EngineStopped,
}
```

**JSON-RPC mapping** (proposed; review F17). On the local doors (P5), framing faults use JSON-RPC's own codes: -32700 parse error, -32600 invalid request, -32601 unknown method (not an unknown command, which is ours), -32602 invalid parameters of the method itself. Every `ErrorCode` has a fixed number from 1000 upwards, in the order above, and its name in `error.data.code`, so a client can match on either. Numbers are never reused.

Proposed rule (API 1.5, S1 7.3): an unknown command is a clear error; unknown fields are ignored; a client built for a newer API gets a clear refusal, never a guess.

### 1.4 Versions

| Level | Rule | Status |
|---|---|---|
| API version | `major.minor`. Minor = additions only. Stage 1 publishes 0.1, every command "preview"; 1.0 and "stable" at the stage 2 gate | Proposed, team decision (S1 7.3; S1 listed it as U5 for the user, but the review, section 3, says it is a numbering choice for the team) |
| Per command, state path, event | `since`, `deprecated { in, replacement }`, `stability: Preview \| Stable`. A name never changes meaning | Proposed (API 1.4, 1.5) |
| Manifest | Has a content hash so a client can cache it | Proposed (S1 7.3) |
| Kit contract version | Each module's namespace is checked against it | Proposed (API 1.5, BL2 V2-070) |
| Library schema, standard, section | Three levels (section 7.5) | Proposed (CR 4.1) |
| Shared files (skins, mappings, settings, layouts) | A common header with kind and `major.minor` format version (section 7A) | Proposed |

---

## 2. P1: Commands and the timeline

### 2.1 Purpose

Make backbone rules 1, 2 and 4 real. Every change to engine state is a command with a time. Nothing else changes state. The audio thread applies commands on the exact sample they name.

### 2.2 Parties

| Party | Role (S1 5.3, proposed) |
|---|---|
| Client | Screen, X1, MIDI, keyboard, test script (`--script`, `--soak`), Cruise, later the Console, scripts, OSC, Combine Assist. Submits commands; reads state |
| Registry | One table of commands, state paths and events, each declared once (S1 5.7). Generates the manifest |
| Dispatcher | One entry point, `submit`. Checks, stamps `Seq` and send time, writes the command log, runs the policy hook (scope, Gig mode) |
| Host | Owns the real-time link: queue to the audio thread, snapshot back, trash queue, scheduler input |
| Audio thread | Owns the true state. Drains the queue at block start, schedules, applies, renders, publishes |
| Replica | Non-real-time copy inside the host. Applies the client's own commands at once so the screen sees its change in the same frame |

### 2.3 Transport

| Leg | Transport | Status |
|---|---|---|
| Client to dispatcher | Function call (`submit`) in process. From stage 2 also the local doors (P5) | Proposed (S1 7) |
| Several producer threads | A short lock among producers only (never the audio thread), designed to become one ring per client thread with a shared sequence counter | Proposed (S1R D2). Open: D2 |
| Dispatcher to audio thread | Single-producer, single-consumer lock-free ring. Big objects are built off the audio thread and handed in inside internal messages; replaced objects come back on a trash queue | Ring and hand-over exist today (S1 5.2). E2 variant B: no measurable delay or callback cost over direct, 0 dropped, 0 reordered, exact-sample landing; **mini PC only, fixed 32-byte slots, no audio device, about half the runs stalled; Yoga run and a re-run with the real `RtCmd` size outstanding** (EXP; review F3, F24) |
| Engine in a second process | Same ring in shared memory | E2 variant C: not worse than B on the mini PC (EXP). Not used in v2 except for plug-in workers (P3) |

### 2.4 Message shapes

```rust
/// Proposed (S1 5.4). serde only on this public form; internal messages carry boxes and are never serialised (S1R D6).
pub struct Command {
    pub name: CommandName,                // "namespace.noun.verb", e.g. "deck.transport.play"
    pub params: Params,                   // typed; the target (deck, unit) is a parameter, not part of the name
    pub when: When,                       // all four forms in stage 1
    pub deadline: Option<Deadline>,
    pub source: Source,
    pub flags: CmdFlags,                  // addendum L15, folded in
    pub group: Option<UndoGroup>,
}

pub struct Source {
    pub client: ClientId,
    pub class: SourceClass,               // follows where the input came from (1.2)
    pub user: UserId,                     // O16, decided; a constant in v2
    pub machine: MachineId,               // O16, decided; a constant in v2
    pub control: Option<ControlId>,       // the stable control id, when the input came from a control
    pub device_time: Option<DeviceTime>,  // the controller event's own time stamp (1.1; S1R D1 condition 2; K1 finding 5)
}

pub struct CmdFlags { pub hand_input: bool, pub dont_record: bool }   // as CLAP's IS_LIVE and DONT_RECORD

/// Added by the dispatcher. Stays off the audio thread (review F3).
pub struct Stamped { pub seq: Seq, pub sent: EngineTime, pub wall_ms: u64, pub cmd: Command }
```

**The internal command form** (proposed, team decision; review F3). `Stamped` holds the public `Command`, with names, parameter maps and strings. It never crosses to the audio thread, because the audio thread would then hold and free heap memory. The dispatcher turns each accepted command into a fixed-size, copyable record:

```rust
/// Internal, engine side only (never public, never serialised; S1R D6).
#[derive(Clone, Copy)]
struct RtCmd {                         // fixed size: 48 bytes target, no heap, no Drop
    seq: Seq,
    code: u16,                         // command number from the registry, fixed per build
    target: u16,                       // deck, unit, slot or block instance
    value: RtValue,                    // f64 | i64 | bool | PreparedRef(u32) | Delta(f64)
    at: RtWhen,                        // a resolved frame, or a beat position to resolve at block start
    deadline: Option<Frame>, late: LatePolicy,
    class: SourceClass, control: u32, flags: u8,
}

enum RtMsg {
    Apply(RtCmd),                                 // a real-time handler
    Prepared { seq: Seq, payload: PreparedBox },  // decoded track, effect instance, loop buffers, cue list (S1 5.3 rule 1)
}
```

Big payloads go only through `Prepared`; the replaced objects come back on the trash queue. A handler that needs a payload refers to it by `PreparedRef`. The flight recorder (3.4) keeps the compact `RtCmd`; a dump joins it to the dispatcher's own log of `Stamped` by `Seq`, off the audio thread. E2 measured fixed 32-byte slots only (EXP, V2-E2 "Variants"), so E2's variant B is re-run with the real `RtCmd` size before this is accepted.

**Registry entry** (proposed, S1 5.7 and 7.8):

```rust
pub struct CommandSpec {
    pub name: &'static str,
    pub owner: &'static str,              // namespace owner
    pub help: &'static str,               // plain sentence; required (build check)
    pub params: &'static [ParamSpec],     // type, unit, range
    pub result: TypeRef,
    pub timing: TimingClass,              // RealTime | Prepared | Job
    pub rate: RateClass,                  // Continuous | Relative | Discrete | Job (2.5)
    pub scope: Scope,                     // Observe | Control | Library | Admin
    pub gig_safe: bool,
    pub writes_library: bool,
    pub undoable: bool,
    pub since: Version, pub deprecated: Option<Deprecation>, pub stability: Stability,
}
pub struct StateSpec { pub path: &'static str, pub ty: TypeRef, pub unit: Unit, pub range: Range,
                       pub access: Access /* Config | Control | Status */, pub rate: RateClass }
```

**The command list.** Stage 1 namespaces (S1 7.2, proposed): `engine`, `deck`, `fx`, `looprec`, `system`, `harvesta` (screen-only). Later: `crate`, `trellis`, `script`, `block.<name>`, and the Package Manager's read-only namespace (API 1.3 calls it `hub`; renamed with the Package Manager on 15 Nov, NAMES). The families, in migration order (S1 5.9, proposed):

| Step | Family | Commands (in words) | Timing class |
|---|---|---|---|
| 6a | Deck transport | play, cue, CUP, reverse, flux, seek (target plus "keep beat phase"), tempo, range, bend, sync, master, key lock, key shift, beat jump, tick | Real time |
| 6b | Loops, hotcues, cues, grid | loop set, in, out, size, move, active; hotcue jump (real time) and hotcue set (prepared, whole list handed in: S1R D1 condition 1); cue and grid edits | Mixed, per path |
| 6c | Mixer | gain, EQ, kills, filter, volume, pan, phones cue, crossfader side, mixer FX; crossfader, curve, auto fade; master, limiter, headroom, Maximizer, routing, mixing mode, output map, EQ and filter type | Real time, mostly continuous |
| 6d | Effects | unit mode, routing, on, dry/wet, effect selection (prepared), knobs, buttons, slot on, Pattern Player, deck assignment | Mixed |
| 6e | Loop recorder, clock, stems | loop recorder buttons and values, Master Clock bpm and bend, stem mutes, stem filter and FX send, stem deck on/off | Real time |
| 6f | Loading | `deck.load` and eject (prepared, a job), preview player | Job |
| 6g | Configuration | `config` fields; recorder and aux ring plumbing as internal messages | Mixed |

About 60 to 80 hand-written actions and about 130 generated setters (S1 5.7). The true count, and the `Ctl` translation table (about 20 of 127 `Ctl` entries are screen-only, S1R D8), are T5 deliverables.

**Toggles** (proposed, S1R D1 condition 3): screens send "set on/off" from what the user saw; true toggles ("flip") are kept for hardware buttons that mean flip.

### 2.5 Ordering and timing guarantees

| Guarantee | Detail | Status |
|---|---|---|
| One global order | Every accepted command gets a `Seq`. The audio thread applies commands due in the same block in `Seq` order | Proposed (S1 5.3). E2: 0 reordered in 38 runs (EXP) |
| "Now" | Start of the next audio block, as today. Delay of an immediate command is therefore up to one block (10.7 ms at 512 frames, 48 kHz), the same as now | Proposed (S1 5.4); measured equal to direct in E2 (EXP) |
| Sample-accurate scheduling | A pre-allocated sorted list of future commands inside the audio thread. A block is split at the frame of each due command. With nothing scheduled, nothing is split and output is bit-identical to today | Proposed (S1 6.2). E2: 0 wrong landings in every clean run (EXP) |
| Beat forms | `AtBeat` and `Next` are resolved to a frame at block start through the tempo map (one entry in stage 1; a list so later stages can add changes) | Proposed (S1 6.2) |
| Prepared before real time | Queue order guarantees a prepared payload (a new cue list) arrives before a later real-time command that uses it | Proposed (S1R D1) |
| Continuous controls (absolute) | Latest value wins, but only between commands for the **same target, from the same source, due in the same block**. A future-dated command is never replaced by a later "now" value, and commands due in different blocks are never merged (addendum L4) | Proposed, team decision (S1 5.3 rule 3; IR-164; narrowed by review F6) |
| Relative controls | A new rate class `Relative` for jog, scratch, encoder steps and other deltas. Deltas for the same target from the same source, due in the same block, are **summed**, never dropped (S1R section 6) | Proposed, team decision (review F6) |
| Discrete rate | Token bucket per client; stage 1 limit very high, mechanism tested. Never coalesced | Proposed (S1 7.4) |
| Block parameters | Parameter changes to a block follow the parameter delivery rule of P3 (4.4a): coalesced per block instance, capped per block, smoothed by the engine only where the block lacks it | Proposed (review F1) |
| Mapped control delay | Budget for a mapped controller move, from the device stamp to the sound: at most **one audio block plus 2 ms** over today's direct path (today: up to one block). The extra hop through the script thread (controller thread, script thread, dispatcher, audio thread) must fit inside the 2 ms. Measured with M2 (control-to-sound) on the Yoga before mapping scripts are promised for gig use (V2-054). Until then, gig mappings keep today's direct path | Proposed (review F10). M2 has no result yet |
| Audio thread never waits | Handlers marked real time must not lock, allocate or read files; the allocation-watching tests run over every one | Proposed rule (S1 5.3 rule 1); the principle is existing practice |
| Epoch | At a sound-card reopen (a DB2 reset mid-set, for example) the scheduler **re-resolves** every beat-based command (`AtBeat`, `Next`) against the new epoch, so Trellis moves and next-bar commands survive. Only commands at an absolute frame of the old epoch are dropped (`StaleEpoch`), and one event names them all | Proposed (S1 6.2; changed by review F14) |
| Output delay | Each output reports its delay; the snapshot carries it | Decided in principle (TS rule 2); shape proposed (S1 6.2) |
| Link-compatible clock | `rusty_link` with a shim, its own task (T11), switchable; gate "3 ms alignment test, including a change of output latency" | Proposed (S1 6.3). Stage: **decided 16 Nov (user)**: stage 2, not stage 1 (U3, below) |

**Decided 16 Nov (user), U3 (S1 U4): Ableton Link goes in stage 2, not stage 1.** The user, verbatim: "i agree with 1, 2 and 3." (ROADMAP decisions register, 16 Nov: "(3) Ableton Link goes in stage 2, not stage 1.")
- Chosen: stage 2. Stage 1 stays smaller and has no C++ build step for Link. Task T11 and its 3 ms alignment test move to stage 2 and the stage 2 gate.
- Considered and not chosen: stage 1, as its own switchable task T11 (the earlier recommendation).

### 2.6 Versioning

Commands are versioned per entry (section 1.4). The internal `RtMsg` is not a public protocol and may change with any build.

### 2.7 Error handling

| Case | Behaviour |
|---|---|
| Unknown command, bad type, out of range | `Ack::Refused` at `submit`; never reaches the audio thread |
| Scope or Gig mode | One policy function in the dispatcher. Stage 1 allows everything; a test proves it is called for every command (S1 7.7) |
| Deadline missed | Per `LatePolicy`; outcome event says which |
| Queue full | The 4,096-slot ring is protected by coalescing; a discrete command that still cannot be queued is refused with `Busy`, never silently lost (proposed) |
| Handler fault on the audio thread | Handlers are pure functions of state plus command, must not panic, and are tested offline (property tests from the manifest, S1 7.8). If one panics anyway, the panic rule below applies |
| Command log | A ring of the last N stamped commands, kept by the dispatcher off the audio thread: the seed of the flight recorder (P2) and the audit log (P5) |

**The panic rule** (proposed, team decision; review F4). One rule for the whole program, because Rust's panic setting applies to the whole program, not to one crate:
1. The whole program, every crate and every test program, builds with `panic = "unwind"` (Rust's default). This is what mlua needs for scripts in the same process (M6; V2-087 build rules).
2. The audio callback catches a panic, fills the block with silence, counts it and raises a flag, as today's app already does (`rt.rs:596` to `601`). The audio thread then carries on with the next block.
3. combine-io sees the flag and writes a flight recorder dump (trigger `Crash`). The audio thread never writes the dump.
4. Handlers, block hosts and script host functions must not panic; tests check this. Catching is the safety net, not the design.
5. Test programs use the same build profile as the product. E1 and E2 were built with `panic = "abort"`, so their re-runs use unwind.

### 2.8 Decided and open

- **Decided:** rules 1, 2, 4 (TS); "now" keeps today's delay (S1 5.4 as a constraint all reviews accept); `user` and `machine` in `Source` (O16, decided by the main chat from V3.0 planning's answer).
- **Proposed:** everything in 2.4 and 2.5, including the internal command form (F3), the coalescing classes (F6), the panic rule (F4) and the mapped-control delay budget (F10); stage 1a keeps the old mirror and three vocabularies, stage 1b is the vertical slice for families 6a and part of 6b (S1R section 3).
- **Open:** D1 (playhead in handlers; R1 behaviour change), D2 (multi-producer), E2 Yoga run, E2 re-run with the real `RtCmd` slot, M2 on the Yoga, API 0.1 (team). **Decided 16 Nov (user):** U3, Link in stage 2 (2.5). See section 9.

---
## 3. P2: Engine to screens

### 3.1 Purpose

Give every reader (Harvesta's screen, the Combine Console, picture tests, later scripts and outside clients) a consistent, recent view of engine state without ever touching the audio thread. Carry the health signals a DJ needs live (the overload meter) and the evidence needed after a glitch (the flight recorder).

### 3.2 Parties

| Party | Role |
|---|---|
| Audio thread | Publishes one snapshot per block: status fields only (S1 5.7, access class `Status`) |
| Host | Holds the replica; applies in-flight commands on top of each fresh snapshot; serves `ask` and `watch` |
| Readers | Harvesta screen (`&Engine` view plus a submitter, S1 5.6), the Console (stage 2), picture tests (one read-only view call, S1R D12), script host (`state.get`) |

### 3.3 Transport

| Leg | Transport | Status |
|---|---|---|
| Audio thread to host | Triple buffer, one producer, one consumer (exists today, `rt.rs`) | Existing |
| Host to several readers | A second stage that fans the snapshot out; the triple buffer has one consumer, so the Console needs this | Proposed (S1R D2 note). Not in S1 |
| Reader reads | `ask(path)` from the newest consistent snapshot; `watch(pattern, max_rate)` as an event stream | Proposed (S1 7.1) |
| Console in stage 2 | An ordinary client of the local door (P5), not a special path | Proposed (API 1.2 reason 4; ROADMAP stage 2) |

### 3.4 Message shapes

```rust
/// Proposed. Generated from the registry's status fields (S1 5.7).
pub struct Snapshot {
    pub at: EngineTime,                   // frame at the end of the block that produced it
    pub applied_upto: Seq,                // last command applied; the replica re-applies anything newer
                                          // (S1R D5: counted per submitted command, not per queue slot)
    // Fixed-capacity lists, never Vec: the snapshot is copied per block, and a Vec would allocate
    // on the audio thread (review F15). Lists, not fixed counts, so stage 5's decks E to H and
    // v3's extra devices fit (review F7; addendum L13).
    pub decks: FixedList<DeckStatus, MAX_DECKS>,        // MAX_DECKS = 8 (A to H, ROADMAP stage 5); v2 uses 4
    pub clock: ClockStatus,                             // tempo, beat phase, bar phase; Link peers later
    pub devices: FixedList<DeviceStatus, MAX_DEVICES>,  // sound cards: a list of one in v2 (L13)
    pub outputs: FixedList<OutputStatus, MAX_OUTPUTS>,  // per output, including cue outputs: delay in frames (TS rule 2; HV-060)
    pub meters: Meters,                                 // levels; high-volume, asked for explicitly (API 1.8)
    pub health: Health,
}

pub struct DeckStatus { pub position: Frame, pub beat: Beats, pub playing: bool, pub loaded: Option<Uid> /* ...generated */ }

pub struct Health {                       // the overload meter (BL2 V2-053, IR-048)
    pub overload_flag: bool,              // set on a late callback; clears 500 ms after the last one
    pub overload_count: u32,              // since start of run
    pub busy_ratio: f32,                  // callback time / block period, smoothed
    pub busy_max_ns: u64, pub busy_sum_ns: u64, pub late: u32,   // today's health log fields, kept (S1 5.8)
    pub panics: u32,                      // caught audio-callback panics (2.7 panic rule)
    pub block_budget: FixedList<BlockBudget, MAX_NODES>,   // per graph node, from stage 5 (TS rule 3)
}

pub struct BlockBudget {                  // per block instance (4.4a)
    pub node: BlockInstanceId,
    pub process_ns: u32,                  // last block, process call without parameter events
    pub param_ns: u32,                    // last block, extra cost of parameter events (measured, 4.4a)
    pub param_events: u16,                // events delivered this block
    pub param_carried: u16,               // events carried to the next block by the cap
    pub state: BudgetState,               // Ok | ParamStorm | TooSlow
}

pub struct Event {                        // what watch delivers
    pub name: EventName,                  // "namespace.noun.happened"
    pub at: EngineTime,
    pub beat: Beats,                      // backbone rule 2: every event has a time in samples and in beats (review F13)
    pub payload: Value,
}
```

Stage 1 events (S1 7.1, proposed): state changes (found by comparing successive snapshots; at most 60 a second for positions, 30 for meters), `deck.loaded`, `deck.ended`, `engine.beat`, `engine.overload`, `job.progress`, `job.done`, plus the `Outcome` of commands (section 1.3).

**The flight recorder** (ROADMAP stage 2; BL2 V2-053; TS section 4: "a flight recorder keeps the last minute of commands and timings on any glitch"). Proposed shape:

```rust
pub struct FlightRecorder {               // fixed-size rings, pre-allocated; the audio thread writes without allocating
    pub commands: Ring<RtCmd>,            // the compact internal form only (P1 2.4; review F3)
    pub blocks: Ring<BlockTiming>,        // one entry per audio block
    pub events: Ring<DiagEvent>,          // the diag::event ring (S1 4.4), drained to the log file by combine-io
}
pub struct BlockTiming { pub frame: Frame, pub callback_ns: u32, pub late: bool, pub queue_depth: u16,
                         pub node_ns: [u32; MAX_NODES] /* from stage 5 */ }

pub struct Dump {                         // written by combine-io, never by the audio thread
    pub trigger: DumpTrigger,             // Overload | ManualMark | Crash | SlowUiLoop
    pub window_s: u16,                    // 60
    pub build: String, pub api: Version, pub machine: MachineState,
    pub commands: Vec<Stamped>,           // RtCmd ring joined to the dispatcher's log by Seq, off the audio thread
    pub blocks: Vec<BlockTiming>, pub events: Vec<DiagEvent>,
}
```

### 3.5 Ordering and timing guarantees

| Guarantee | Status |
|---|---|
| A snapshot is consistent: every field from one block | Existing (triple buffer) |
| The screen sees its own change in the same frame (the replica applies submitted commands at once); the next snapshot corrects it | Proposed (S1 5.3 "Replica") |
| A reader that runs on time sees state no older than one screen frame plus one block | Proposed target, to measure |
| `watch` rates are capped per subscription. A slow reader loses intermediate state values, never the must-arrive events (`Outcome`, `deck.loaded`, `job.done`) | Proposed (API 1.8). Which events are must-arrive is open |
| The audio thread never waits for a reader | Existing rule |

### 3.6 Versioning

Snapshot fields are state paths in the manifest, versioned as in section 1.4. A flight recorder dump carries the build id and API version so a newer tool can read an old dump. Proposed: the dump is JSON lines, one record per line, the first line a header.

### 3.7 Error handling

| Case | Behaviour |
|---|---|
| Reader too slow | Skips intermediate snapshots and reads the newest. Never blocks the host |
| Screen loop slow | Health log notes a slow event loop (IR-048) and may trigger a dump |
| `ask` of an unknown path | An `UnknownPath` error (now in `ErrorCode`, 1.3) |
| Overload | Flag set, count raised, `engine.overload` event, dump written. Proposed: at most one dump a minute |

### 3.8 Decided and open

- **Decided:** the overload meter and flight recorder belong to stage 2 (ROADMAP stage 2 row); today's health log fields are kept (S1 5.8).
- **Proposed:** all shapes above; the replica inside the host (S1 D4, accepted by S1R).
- **Open (team decisions):** the fan-out to several readers (O7; a v3 dependency for remote screens and the lighting feed, not a nice-to-have: addendum, folded in); which events are must-arrive; the dump format; whether IR-048's 500 ms clear time suits Harvesta.

---

## 4. P3: The block contract

### 4.1 Purpose

Backbone rule 3: the fixed signal path becomes a graph of blocks (sources, slots, buses, outputs) with delay compensation, spread across processor cores, each block with a time budget. Every deck type, effect and instrument is a block (NAMES: "technically a CLAP component"). Outside plug-ins join the same graph.

### 4.2 Parties

| Party | Role |
|---|---|
| Engine host | Loads, activates and processes blocks; owns the graph and the delay compensation |
| Our own blocks | Written with the Combine Kit as CLAP plug-ins (MOD "Two levels": "CLAP is our own format") |
| Outside CLAP plug-ins | Loaded by the same host code, inside the worker process (isolation rule below) |
| Outside VST3 plug-ins | Loaded through an adapter that makes a VST3 plug-in look like a CLAP component (MOD "Two levels"; BL2 V2-073), inside the worker process |
| Plug-in worker process | Outside plug-ins run in a hidden worker process with a time budget (BL2 V2-073) |

**The isolation rule** (proposed, team decision; review F11). One rule decides where a block runs:
- **In process:** only blocks built from our own tree, with our build profile (2.7 panic rule) and our tests. This includes an open-source engine we take in as source and build as our own block, for example a synthesizer engine for V2-096: once it is in our tree and passes the block tests, it counts as ours.
- **In the worker:** every other plug-in, CLAP or VST3, including Surge XT as a binary.
- **Until the worker exists (stage 8):** outside plug-ins load only in test builds and on the test bench, as in E1. Gig builds of stages 5 to 7 carry our own blocks only. So stage 6's instruments are our own blocks, or wait for stage 8.

### 4.3 Transport

| Case | Transport | Status |
|---|---|---|
| Our blocks | In process, the CLAP C ABI through clack-host 0.2.0 | E1 partial pass: two clack example plug-ins hosted with no extension of our own; host layer about 120 lines (EXP). Then Surge XT 1.3.4, an independent plug-in, hosted in portable mode on the mini PC, with nothing written under OneDrive: items 1 to 3 pass, 775 parameters, 12 of 12 tried change the sound (EXP addendum). Parameter cost is high (4.4a) |
| Outside plug-ins | CLAP inside a worker process; audio and events over shared-memory rings (the pattern of E2 variant C) | Proposed. Not measured with audio. E1 hosted Surge in process, for the test only |
| VST3 | The adapter, in the worker process | Agreed direction (MOD, V2-073). Adapter not designed. VST3 SDK MIT-licensed since Oct 2025 (MOD) |
| Across the wire | Never a plug-in format: our own link (P7) | Agreed direction (MOD "Two levels") |

### 4.4 Message shapes

The CLAP ABI is itself the message format for audio, parameters, note events and state. Our layer adds a block descriptor and the graph.

```rust
/// Proposed. What the engine knows about each block.
pub struct BlockDesc {
    pub id: BlockId,                      // fixed text id: maker plus name, never a display name (TR 2.2 "Effect identity")
    pub version: String,
    pub sound_rev: u32,                   // raised only when the sound changes (TR 2.2)
    pub state_layout: u32,                // settings-layout version (TR 2.2)
    pub kind: BlockKind,                  // Effect | Instrument | DeckType | Source | Bus | Output
    pub format: BlockFormat,              // Clap | Vst3ViaAdapter
    pub isolation: Isolation,             // InProcess | Worker (isolation rule, 4.2)
    pub repeatable: bool,                 // true only for our own blocks with seeded randomness (1.1; review F16)
    pub ports: Vec<PortDesc>,             // built off the audio thread; never copied per block
    pub params: Vec<ParamDesc>,
}

pub struct PortDesc { pub id: u32, pub dir: Dir, pub kind: PortKind /* Audio { channels } | Note | Midi */, pub main: bool }

pub struct ParamDesc {                    // from CLAP params; becomes the block's control list
    pub clap_id: u32,                     // (BL2 V2-073: "its parameters become the deck's control list")
    pub path: String,                     // state path under block.<name>
    pub name: String, pub unit: Unit,
    pub min: f64, pub max: f64, pub default: f64,
    pub flags: ParamFlags,                // stepped, automatable, modulatable, hidden
    pub smoothing: Smoothing,             // OwnSmoothing | HostRamp | None (4.4a)
}

pub struct GraphNode { pub block: BlockInstanceId, pub latency_frames: u32, pub tail_frames: Option<u32>,
                       pub budget_us: u32, pub core_hint: Option<u8> }
pub struct GraphEdge { pub from: (BlockInstanceId, u32 /* port */), pub to: (BlockInstanceId, u32) }
```

**Parameters and the command list.** A parameter change from any client is a command in `block.<name>` (P1) with a `When`. The host turns it into a CLAP parameter event at the right sample offset inside the block's process call, following the delivery rule in 4.4a. CLAP requires events sorted by time, so the host sorts them: E1's first run showed that an unsorted stream makes a plug-in panic (EXP). Only declared parameters are reachable (API 1.9).

### 4.4a The parameter delivery rule (proposed, team decision; review F1, blocker)

**Why.** E1 hosted Surge XT 1.3.4 (EXP, "V2-E1 addendum"). Ten parameter changes per block, over 1,000 blocks, gave a median of 1.1 ms but a **p99 of 49 ms and a maximum of 183 ms per block, against a 10.7 ms block** (512 frames at 48 kHz). A burst of 10,000 changes in one block took 1.6 s. The two small example plug-ins had shown almost no cost (p99 under 0.002 ms), so the cost is in the plug-in, not in our host. Without a rule, a few knob turns on a synth would overrun the block, and the overrun rule would then bypass or silence it. The ROADMAP outcomes log (15 Nov) names this as an input for the block contract.

**The rule.** Every parameter change for a block passes through the host's per-instance parameter queue before the process call:
1. **Coalesce per block instance.** Within one audio block, keep one value per parameter per block instance: the latest one wins. This applies to absolute parameter values and to CLAP modulation amounts. Stepped parameters are coalesced the same way. A change that belongs to a later block (its `When` lands later) is held for that block, never merged forward.
2. **Cap the events per block.** Each block instance receives at most `param_cap` parameter events per audio block. Proposed start: 8, set from the Yoga measurement below. The rest are carried to the next block, oldest-changed parameter first, so no parameter starves. Because of rule 1, a carried value is always the freshest one. The cap is per instance, so a storm on one synth never delays another block's parameters.
3. **Smooth on the engine side only where the block lacks it.** Each parameter declares `smoothing` (`ParamDesc`):
   - `OwnSmoothing`: the block smooths itself. The host sends the value once and adds nothing on top.
   - `HostRamp`: the block does not smooth, and the parameter is continuous. The host turns one value change into a short ramp of up to 4 events spread over the block, inside the cap.
   - `None`: stepped or switch parameters. Sent as one event.
   Our own blocks set the flag through the Kit. CLAP has no field for it, so an outside plug-in defaults to `OwnSmoothing`. The test bench's click check (as in trellis-ramps-t3-results.md) sets `HostRamp` for a parameter that clicks, and the result is stored per plug-in.
4. **Measure the parameter cost.** The test bench measures, per block instance, the process time with and without parameter events, at 0, 1, 2, 3 and 10 changes per block and in a burst. The same split is reported live in `Health` (`BlockBudget.process_ns` and `param_ns`, 3.4). Re-measure on the Yoga with an audio device at realistic rates: 1 to 3 changes per block, the rate a mapped knob sends.
5. **Tell a parameter storm from a slow block** (changes the overrun rule in 4.5 and 4.7):
   - **Parameter storm:** an overrun in a block that carried parameter events, while the same instance's recent blocks without parameter events are within budget. The host halves that instance's `param_cap` (down to 1), reports `block.param_storm` naming the block, and shows the amber indicator. It **never bypasses or mutes** the block for a storm. The cap recovers step by step after 2 s without a storm.
   - **Block too slow:** overruns in blocks without parameter events, in at least 3 of the last 8 blocks. Then the existing rule applies: an effect is bypassed, an instrument is muted, the indicator turns red, and an overload event names the block (P2).
   So a synth is never muted for knob turning.
6. **Gate.** If Surge XT at 1 to 3 changes per block still overruns on the Yoga under this rule, plug-ins of its class are not for live use in process. They wait for the worker (isolation rule, 4.2), where an overrun cannot take down the main audio thread.

**Latency reporting.** Each block reports its latency through the CLAP latency extension. The engine sums each path and delays the shorter paths so they line up (TS rule 3: "a plugin that adds 10 ms must not put one deck 10 ms late"). When a latency changes, the host re-plans the graph off the audio thread and swaps it in as a prepared message (proposed). Not yet tested: neither E1 plug-in had a latency or tail extension (EXP item 5).

**State.** CLAP state save and load. A block's saved state goes into its owner's section of the track record, or into the layout (P6, P8). With the example plug-ins the state round trip was byte-identical (EXP item 4). With Surge XT the state (50,363 bytes) saved and loaded, but the reloaded instance did not match the original render (max diff 0.38, about as large as a fresh default's 0.41), probably from Surge's random start phase; unconfirmed (EXP addendum). So the state check for outside plug-ins compares parameter values after reload, not the rendered sound, and they are marked not repeatable (1.1).

**Clock.** Blocks get tempo, beat, bar and play/stop from the engine clock through CLAP transport information (BL2 V2-073 deck contract). Proposed.

### 4.5 Ordering and timing guarantees

| Guarantee | Status |
|---|---|
| Parameter events inside one process call are sorted by sample offset | Required by CLAP; the host enforces it (EXP) |
| Every path to one bus is delay-compensated so they line up | Rule decided (TS 3); method proposed |
| Each block has a time budget. A parameter storm throttles the block's parameter cap and never bypasses it; a block that is too slow is bypassed (effect) or muted (instrument) and its indicator turns red (TR 3.3 for slot effects; 4.4a rule 5) | Proposed for all blocks |
| Parameter events per block instance: one value per parameter, at most `param_cap`, the rest carried | Proposed (4.4a) |
| Blocks are spread across cores | Stage 5 must (ROADMAP "To check": M3 showed four key-locked stem decks overload one audio thread) |
| Instance creation and activation never on the audio thread | Proposed (S1 5.3 rule 1) |

### 4.6 Versioning

| Item | Rule | Status |
|---|---|---|
| CLAP ABI | The CLAP version clack-host supports, recorded per block | Proposed |
| Kit contract | A module's blocks declare the Kit contract version; the Package Manager checks it (BL2 V2-070 rule 3) | Proposed |
| Block identity | id, version, sound revision, settings-layout version, state hash (TR 2.2) | Proposed (Trellis needs it first) |

### 4.7 Error handling

| Case | Behaviour |
|---|---|
| Plug-in panic | clack catches it; the call fails with "ProcessingFailed"; the host treats that as a plug-in fault and mutes the block (EXP E1 finding). This relies on unwind, the program-wide panic rule (2.7) |
| Budget overrun, parameter storm | Halve the instance's `param_cap`, amber indicator, `block.param_storm` event. Never bypassed or muted (4.4a rule 5) |
| Budget overrun, block too slow | 3 of the last 8 blocks over budget without parameter events: bypass (effect) or mute (instrument), red indicator, overload event naming the block (P2) |
| State names a block that is not installed | The slot plays raw; the section is kept untouched as `owner_missing` (CR 3.6, 4.3) |
| Worker process dies | Proposed: its blocks go silent (instruments) or bypass (effects); the engine keeps running; an event names them |
| Repeated load and unload | E1 item 9: 200 cycles, no leak seen (EXP) |

### 4.8 Decided and open

- **Agreed direction:** CLAP as our format, VST3 through an adapter, never a plug-in format across the wire. Conditional on E1 closing (ROADMAP stage 5 "CLAP-compatible if E1 passes"; MOD lines 345 and 397 "Dev to confirm"; V2-073). ROADMAP gate item 4 says only "mostly decided; to collect in one place", so this is not counted as decided (review F9).
- **Proposed:** clack-host as the host layer (E1 points that way); the parameter delivery rule (4.4a); the isolation rule (4.2); every shape above.
- **Open:** the parameter cost re-measured on the Yoga with an audio device at 1 to 3 changes per block; the latency extension tested with a real latency (E1 item 5); plug-in screens (E1 item 6, with the user present); the thread-pool extension (item 7); the 60 minute Yoga soak (item 8; the host needs an audio-device path first, about half a day); the worker-process audio path; how much of CLAP's note and MIDI ports v2 needs. The independent plug-in is done (Surge XT, EXP addendum).

---

## 5. P4: The script host API (Luau via mlua)

### 5.1 Purpose

Scripts on the command list (BL2 V2-087): controller mappings, event scripts, action cues in a song's record, and user buttons. A script can do only what any other client can do. The user's rule (MOD "Scripting", via API 1.2): nothing a script does is possible only by script, and nothing the screen does is closed to scripts.

### 5.2 Parties

| Party | Role |
|---|---|
| Script | One sandboxed Luau state per script (K1) |
| Script host | One thread holding every state; never the audio thread (K1 section 2) |
| Dispatcher | Receives the host's commands as an ordinary client. A mapping script's commands carry `SourceClass::Hand` with the hand's control id and device time; event scripts, action cues and macros carry `SourceClass::Script` (P1 1.2; review F5) |
| Host replica | Answers `state.get` from the last snapshot (P2) |
| Screen | Shows the console, the generated settings page, the scopes a script asks for |

### 5.3 Transport

In process. Events and state go to the script thread by channel; commands and log lines come back by channel (K1 `ScriptThread`). mlua's states are not `Send`, and this design does not need them to be. **Built and tested** as K1 (11 tests, mini PC). **Decided:** one script thread, all-or-nothing handler calls and the replay format are adopted rules of V2-087 (BL2 V2-087, "Rules adopted"; review F12).

A mapped controller move takes one more thread hop than today (controller thread, script thread, dispatcher, audio thread). Its delay budget is in P1 2.5 ("Mapped control delay"): K1 measured the script's own cost only, so M2 on the Yoga must show the whole path before mapping scripts are used at a gig (review F10).

### 5.4 Message shapes

What a script sees (K1 section 1; the exact surface is as built, proposed for adoption):

| Global | Shape |
|---|---|
| `cmd.send(path, value, {at = ...})` | `path` must be a manifest command; `value` typed (bool, number, trigger, text); `at` is `"now"`, `"next_beat"`, `"next_bar"` or a beat number. The host only stamps; the engine's scheduler places it |
| `state.get(path)` | A published state path; any other name stops the script |
| `settings.declare{...}`, `settings.get(name)` | Declared settings (name, type, default, label, min, max) give the schema for a generated settings page |
| `log.info`, `log.warn` | The script console, tagged with the script's name |
| `components.Button{...}`, `components.Pot{...}`, `components.set_shift` | A small Components-style mapping library with a shift layer |
| Handlers | `on_control(name, value)`, `on_beat(deck, beat)`, `on_bar(deck, bar)`, `on_load(deck, title)`, `on_cue(deck, n)`, `on_button(n)` |

Host side (proposed Rust shapes around K1):

```rust
pub enum ToScripts {
    Control { name: String, control: ControlId, value: f64, device_time: DeviceTime },   // K1 finding 5: carry the hand's time stamp
    // The strings here live on the script thread only; nothing on this channel reaches the audio thread.
    Beat { deck: u8, beat: Beats }, Bar { deck: u8, bar: u32 },
    Loaded { deck: u8, title: String }, CueReached { deck: u8, n: u32 },
    Button { n: u32 },
    State { path: String, value: Value },                          // pushed snapshot values
    Add { name: String, source: String }, Reload { name: String, source: String }, Stop { name: String },
}
pub enum FromScripts {
    Commands { script: String, cmds: Vec<Command> },               // all commands of one handler call, or none
    Log { script: String, level: Level, text: String },
    Status { script: String, status: ScriptStatus },               // Running | Stopped(reason)
    SettingsSchema { script: String, schema: Vec<SettingSpec> },
}
```

The script's view of the manifest is the subset of V2-089 that scripts need (commands and state with types); generated from the registry, it also gives the type hints (K1 finding 4; BL2 V2-092).

### 5.5 Ordering and timing guarantees

| Guarantee | Status |
|---|---|
| A handler call is all-or-nothing: if it fails, none of its commands are sent | Built (K1); decided, an adopted V2-087 rule |
| Commands from one handler keep their order and get consecutive `Seq` | Proposed |
| `at = "next_bar"` is measured from the time of the triggering event, not the script's run time | Proposed (K1 finding 5); needs the stamped envelope (P1) |
| Per-call budget 2 ms (25 times that for loading), checked by Luau's interrupt | Built (K1) |
| Memory limit 4 MB per state | Built (K1) |
| Cost | 8 mapping scripts at 1,000 events a second: under 1 % of a core; one thread for all scripts is enough (K1 test and finding 7). Decided: one script thread (V2-087 rules adopted) |
| Delay of a mapped control | Within the P1 budget (one block plus 2 ms over today); M2 on the Yoga to confirm | Proposed (review F10) |
| Priority | A mapping script passes on the hand's class, so the hand still wins. An event script loses to the hand and to Trellis on the same control (MOD lines 566 and 724). Applied by per-control ownership in the engine (P1 1.2) | Decided for the order; class rule proposed (review F5) |

### 5.6 Versioning

Scripts state the API version they were written for and the scopes they need, in their own manifest (API 1.7 rule 4; proposed). A script that uses a deprecated command keeps working until the next major API version. Recorded controller input for tests uses K1's plain-text `replay` format (`control play 1`, `bar a 4`, ...), decided as the V2-087 test format (V2-087 rules adopted). Before it is shared it gets a first-line header with kind and version, as every shared file does (P8, 7A.3).

### 5.7 Error handling

| Case | Behaviour (K1, built) |
|---|---|
| Runtime error, unknown name, wrong type, bad `at` | That script is `Stopped(reason)`; others run on |
| Over budget or over memory | Stopped; its buffered commands dropped |
| Panic in a host function | Caught (`catch_unwind`); that script stops. This works because the whole program uses unwind (the program-wide panic rule, P1 2.7; the panic setting cannot be set per crate). Proposed: install a panic hook that writes to the console and the health log, not stderr (K1 finding 3) |
| Broken reload | The old version keeps running; the reason is logged |
| Sandbox | No io, os.execute, require, loadfile, dofile, debug, string.dump or bytecode; host tables read-only. Order: host globals, mapping library, sandbox, then the script (K1 finding 1) |

### 5.8 Decided and open

- **Decided:** Luau via mlua, one sandboxed state per script, never on the audio thread (V2-087 as recorded in K1; M6); the adopted V2-087 rules: host API before the sandbox, all-or-nothing calls, faults to the console, stamped controller events, the replay format, one script thread (BL2 V2-087).
- **Proposed:** the K1 surface as the v2 script API; the class rule for mapping scripts (F5); the delay budget (F10).
- **Open:** the fourth place (action cues stored in the record, needs P6 and the cue `action` kind, CR 3.5); script packages and the badge rule; Mixxx, TSI and VirtualDJ mapping imports (they convert into the shared mapping file, P8); M2 on the Yoga.

---

## 6. P5: The Combine API doors and Combine Assist (MCP)

### 6.1 Purpose

One API, several doors (API 1.2). The meaning (names, types, scopes, time) is shared; a door adds only framing, authentication and encoding. Backbone rule 1 forbids a second path, so every door ends at the same dispatcher (P1) and the same `ask` and `watch` (P2).

### 6.2 Parties

| Audience | Door | Stage | Status |
|---|---|---|---|
| Blocks and modules, through the Kit | In process, the same messages, no serialisation | 1 and 5 | Proposed (API 1.2) |
| Scripts | In process through the script host (P4) | 5 | Proposed |
| Other local programs, the Console | Named pipe (JSON-RPC 2.0, one message per line); WebSocket on 127.0.0.1 with Origin checks; loopback OSC off by default | 2 | Proposed (API 2.3; BL2 V2-090, V2-092) |
| Combine Assist (an AI application) | MCP over stdio, from the same exe started in a quiet mode with no window; it is a client of the local pipe | after stage 4 | Proposed (API 3.5; BL2 V2-093) |
| Other laptops, phones, lighting | Over the network | v3 | Reserved (P7; BL3 V3-008) |

### 6.3 Message shapes

**The three verbs** (S1 7.1, proposed): `do` (submit a command), `ask` (read state), `watch` (subscribe to events). Plus jobs: a long task returns a `JobId` at once, progress and completion arrive as events, the client can cancel (S1 7.5; stage 1 for `deck.load` only).

**JSON-RPC 2.0 framing on the local doors** (proposed, API 2.3):

```rust
// Request: {"jsonrpc":"2.0","id":7,"method":"do","params":{ <Command as JSON> }}
pub enum Method {
    Hello { client_name: String, api: Version, wants_scopes: Vec<Scope>, token: Option<String> },
    Do(Command), Ask { path: String }, Watch { pattern: String, max_rate_hz: u16 }, Unwatch { sub: u32 },
    JobCancel { job: JobId }, Manifest { if_hash: Option<Hash32> },
}
// Response: {"jsonrpc":"2.0","id":7,"result":{ <Ack> }} or {"error":{"code":..,"message":..,"data":{"code":"OutOfRange"}}}
// Notification (no id): {"jsonrpc":"2.0","method":"event","params":{ <Event> }}
pub struct Welcome { pub api_range: (Version, Version), pub manifest_hash: Hash32, pub granted: Vec<Scope>, pub client: ClientId }
```

**Scopes and pairing** (API 1.7, proposed; stage 2 per S1 7.7): four additive scopes `observe`, `control`, `library`, `admin`. A new client gets `observe`. Pairing once, by the user, on the screen; a token stored with user-only file permissions; never returned by any query. Scopes can be grouped into named roles (for v3: master, DJ, watch; addendum L8, folded in); v2 needs no roles but the grant list allows them. `admin` only from the screen, never from any client. Every changing command goes to the audit log: who, when (engine and wall time), what, result, undo group.

**The manifest** (S1 7.8, proposed): per command, state path and event, as in `CommandSpec` and `StateSpec` (section 2.4), with JSON Schema for types (API 1.6: MCP tools carry JSON Schema). Generated by a `cargo xtask` from the registry, never written by hand. From it: reference docs, property tests, coverage report; later script bindings, the OSC address list, MCP tools, pairing text, the Package Manager's compatibility report.

**MCP mapping** (API 3.4, proposed):

| MCP | Combine API |
|---|---|
| Tool | One command, or a few hand-written task tools ("check this playlist") |
| Tool schemas | Manifest parameter and result types |
| Resource | A state path or query result: track record, playlist report, log, audit log, flight recorder dump |
| Resource subscription | A `watch`, rate-limited |
| Prompt | Hand-written playbooks: gig prep, set order, missing track, after-glitch review, write a script |
| Long task (Tasks extension) | A job |
| Elicitation | Confirmation for `library` commands, as an extra only |

The adapter adds no capability: if the Combine API cannot do it, MCP cannot.

### 6.4 Ordering and timing guarantees

| Guarantee | Status |
|---|---|
| Per connection, requests are answered in the order received; events on one connection keep engine order | Proposed |
| A command from a door gets the same `Seq` order and `When` handling as an in-process one | Proposed (follows from rule 1) |
| Rate classes as in P1; over the limit gives a "slow down" reply, not silence | Proposed (API 1.8) |
| MCP latency does not matter: it never touches live sound | API 3.3 |
| Doors never run on the audio thread | Proposed (API 3.3 "Cost") |

### 6.5 Versioning

The client states the version it was built for in `Hello`; the engine replies with the range it supports; a mismatch is a clear refusal (API 1.5, the OBS WebSocket model). MCP's own protocol-version field is handled by the adapter. The MCP adapter is thin and generated mostly from the manifest, so an MCP revision is a small rewrite of one module (API 3.3).

### 6.6 Error handling and safety rules

| Case | Rule | Status |
|---|---|---|
| Gig mode | The engine refuses every non-`gig_safe` command and all `library` and `admin` commands, whoever sends them; the check is in the one place every door shares. Gig mode is one switch: perform mode and the Package Manager's gig lock are the same thing | Proposed (API 1.7 rule 6). One switch: **decided 16 Nov (user)** (U4, below) |
| Assistant writes to the library | Never applied directly: a proposal with a diff that the user applies in Crate (the two-key rule) | Proposed (API 3.3) |
| Assistant and live controls | No `control` scope for assistants in v2 | Proposed (API 3.3, 3.6). Right for v2: **decided 16 Nov (user)** (U5 (c), below) |
| Assistant starts analysis jobs; what leaves the laptop | Analysis jobs run without a yes, never in Gig mode. Nothing leaves the laptop without the user's yes, per assistant and per query, with a privacy setting that strips paths and personal fields | **Decided 16 Nov (user)** (U5 (a) and (b), below) |

**Decided 16 Nov (user), U4 (O13): perform mode and the Package Manager's gig lock are one switch, called "Gig mode".** The user, verbatim: "agree with 4".
- Chosen: one switch. Turning on Gig mode also locks installs and updates, and the reverse. One name on screen; nothing to forget at a gig.
- Considered and not chosen: two switches (a package lock for a whole week of gigs with perform mode off while preparing).

**Decided 16 Nov (user), U5 (O14; API 3.3): Combine Assist's limits.** The user, verbatim: "for 5. i accept (a), (b) and (c)".
- (a) Analysis jobs: Assist may start analysis jobs (read-only on music, writes only analysis data) without asking each time, and shows them in the job list. Never in Gig mode. Anything other than analysis still needs a yes. Considered and not chosen: a yes before every job.
- (b) What may leave the laptop: nothing without the user's yes, per assistant and per query, with a privacy setting that strips paths and personal fields. Considered and not chosen: sending track titles, tags or library statistics without that yes.
- (c) Live control: no live control in v2 (no `control` scope for assistants). Considered and not chosen: a `control` scope after pairing.
| Library text as instructions | Library text is returned in marked data fields; no tool turns text in a tag into a command | Proposed (API 3.3) |
| Never exposed | The audio thread; any command that deletes, moves, renames or writes into a music file (it does not exist); free write paths; install and update; pairing and scope grants; secrets; undeclared block internals | Decided as a hard rule for music files (user's hard rule; API 1.9); the rest proposed. Stage 1 test fails if any registry entry looks like a write path (S1 7.6) |
| Remote MCP over the internet | Not offered | Proposed (API 3.6; BL3 V3-009 "not recommended yet") |

### 6.7 Decided and open

- **Decided:** one API across the suite and an MCP server on top of it were asked for by the user (BL2 V2-093: "an MCP server for added flexibility and interactivity"); the no-music-file-change rule.
- **Proposed:** everything else in this section.
- **Open (team decisions):** OpenRPC or our own manifest format (O12; API 1.6 defers it); the official Rust MCP SDK (not checked, API 3.5).
- **Decided 16 Nov (user):** U4 one switch, Gig mode; U5 Combine Assist's limits (a, b, c above).

---

## 7. P6: Library and track-record formats

### 7.1 Purpose

One song record shared by every module, stored safely, readable by older builds, never written into the music file. Backbone rule 4 applies: the library is a service that parts talk to by message.

### 7.2 Parties

| Party | Role (CR 1.3) |
|---|---|
| Library service | One thread (later perhaps a process) that owns every SQLite connection |
| Harvesta (connection role `gig`) | Reads records before play; writes tiny, rare rows (a play, a section save). In performance mode it writes only to the session journal `session.db`, never to `crate.db` (7.3a) |
| Crate (role `prep`) | Edits, imports, exports |
| Background jobs (role `background`) | Analysis, hashing, relink scans; lowest priority |
| Modules | Get shared data plus their own section, through the service; never open the file |
| Audio thread | Never calls the database. Data arrives on a loading thread before play |

### 7.3 Transport

Messages to the library service ("give me the record for this id", "save this cue", "run this query"); the service talks to one SQLite file per library in WAL mode, plus a content-addressed blob folder (CR D1, D2). Other windows learn of changes from SQLite's `data_version` pragma and a `rev` counter (CR 1.3). In a performance Crate is read-only and Harvesta writes only a small session journal (CR D3). The gig library copy is a frozen copy made with SQLite's backup function (CR D4).

### 7.3a Performance mode (proposed, team decision; review F8)

- In performance mode every write from Harvesta (`SaveCue`, `SaveSection`, `AddPlay`) goes to the session journal `session.db` (CR D3, line 68). The request carries no choice: the library service routes it by the mode.
- A gig write never waits on `crate.db`. The journal is Harvesta's own file, so there is no other writer to wait for.
- Reads in performance mode come from the frozen gig copy plus the journal on top.
- After the gig, a `FoldIn` job merges the journal into the library (CR line 120). A change is applied only if the library's version of that row has not changed since the gig started (the gig-session merge rule, CR 3.7). Otherwise the job replies with a conflict for that row, and Crate shows both values for the user to pick.
- The storage spike's check "no writes to the library in performance mode" (CR line 947) is the test for this rule.

### 7.4 Message shapes

The tables are specified in CR section 3; this spec does not repeat them. The protocol-facing shapes (proposed):

```rust
pub enum LibraryRequest {
    GetRecord { uid: Uid, with_sections: Vec<String> /* owners */ },
    Query { smart: QuerySpec, limit: u32 },
    SaveCue { record: Uid, cue: Cue, if_rev: Option<u64> },
    SaveSection { record: Uid, owner: String, section_version: u32, schema_id: String,
                  payload: Json, summary: Json, if_rev: Option<u64> },
    AddPlay { record: Uid, at_ms: u64, deck: u8 },
    StartJob { kind: JobKind /* Analyse | Hash | Relink | ExportPack | FoldIn { session: Uid } */, scope: Selection },
}
// Every write also carries its origin: user, machine and time (addendum L16, folded in), so a later
// two-way sync (V3-010) can merge changes. Paths are never identity (L12).
pub enum LibraryReply { Record(RecordView), Rows(Vec<RecordView>),
                        Saved { rev: u64, to: WriteTarget /* Library | SessionJournal */ },
                        Conflict { current_rev: u64 },
                        FoldInConflicts { rows: Vec<FoldInConflict> },   // one per row changed both in the gig and in the library
                        Refused { code: ErrorCode /* the one list, 1.3 */ }, Job(JobId) }

/// Identity (CR 2.1, 2.2, 3.2)
pub struct RecordIdentity {
    pub uid: Uid,                          // stable, 128 random bits, time-ordered (CR D5)
    pub quick_id: Hash32,                  // BLAKE3 of payload size plus three 64 KiB samples (level 1)
    pub audio_hash: Option<Hash32>,        // BLAKE3 over the whole audio payload, tags excluded (level 2), filled in the background
    pub pcm_md5: Option<[u8; 16]>,         // FLAC STREAMINFO MD5, free; used for cross-format matching (Q8, decided)
    pub fuzzy_fp: Option<Hash32>,          // blobref to an acoustic fingerprint (level 3), on demand
    pub sample_rate: u32, pub duration_frames: u64, pub time_origin: String /* "cp1" */,
}

/// A cue (CR 3.5): integer frames at the record's rate, from a named time origin (CR D7)
pub struct Cue { pub id: Uid, pub kind: CueKind, pub bank: Option<Bank>, pub slot: Option<u32>,
                 pub pos_frames: Option<u64>, pub end_frames: Option<u64>, pub loop_beats: Option<(u32, u32)>,
                 pub name: String, pub colour_rgb: Option<u32>, pub order: u32, pub locked: bool }
```

**`audio_hash`.** BLAKE3 over the compressed audio payload only, per format: MP3 frames between the ID3v2 tag and any ID3v1 or APE tag; FLAC frames after the metadata blocks; WAV `data`; AIFF `SSND`; M4A the `mdat` boxes (a file can hold more than one; CR line 976). A tag edit never changes it. **Decided** (CR Q8): the payload hash is the identity (the user, 15 Nov: "For question 8, I'll take your recommendation"); FLAC's built-in checksum is used for cross-format matching, and only WAV needs a decoded checksum (V2.0 REQ's T4 decisions, CR line 974). This replaces IR-075's "hash of the decoded audio".

**Sections** (CR 3.6): one module's memory for one song; owner, `section_version`, `schema_id`, JSON payload (soft 256 KB, hard 4 MB, bigger data as blobs), a 1 KB summary, `time_mode`, state (`ok`, `newer_than_build`, `owner_missing`, `migrating`). A module reads and writes only its own section; unknown sections and unknown keys are kept byte for byte. Trellis is one section, owner `trellis` (CR 3.7, TR 2.2): positions in ticks of 1/960 beat from the grid's first beat, an audio anchor in frames, and a grid snapshot for re-pinning.

**File form** (CR 4.5): one JSON file per song (`.cprec`), per playlist (`.cplist`), or a zipped package (`.cplib`) with blobs; a JSON Schema published with the standard (IR-087). Import matches by fingerprint, so the file form works across laptops.

### 7.5 Ordering, consistency and versioning

| Item | Rule | Status |
|---|---|---|
| Writes | Serialised by the one service; batches under 25 ms for `prep`, pausing more when the `gig` connection is active | Proposed (CR 1.3) |
| Optimistic check | A save may carry `if_rev`; a stale one gets `Conflict` (gig-session merge: replaced only if the library's version has not changed since the gig, CR 3.7) | Proposed |
| Every table | `rev` (library-wide counter) and `modified_at` | Proposed (CR 3.1) |
| Three version levels | Database schema (`user_version`), the standard (`major.minor`), each section (`section_version`, `schema_id`) | Proposed (CR D9, 4.1) |
| Older build, newer library | `reader_min` and `writer_min` in `library_meta`: refuse, open read-only, or work, with a plain message | Proposed (CR 4.3) |
| Migrations | Backup first, dry run, one transaction where possible, verify before commit, no downgrade | Proposed (CR 4.2; D10) |
| Gig app | Never migrates a section in performance mode; writes only to the session journal (7.3a) | Proposed (CR 4.4; review F8) |

### 7.6 Error handling

| Case | Behaviour |
|---|---|
| Database busy | Outside performance mode: `gig` waits 250 ms and retries on its own thread; `prep` and `background` wait 2 s (CR 1.3). In performance mode the gig writes only to `session.db`, so it never waits on the library (7.3a) |
| Failure while writing | SQLite transaction rolls back; the service reports in plain words (CR 1.6) |
| Unknown enum value | Kept as `x:<text>`, never rejected (CR 3.1) |
| Missing file | Record state `missing`; cues may be `pending` with null `pos_frames` (CR 3.5) |
| A request to touch a music file | No such request exists (hard rule) |

### 7.7 Decided and open

- **Decided:** SQLite (CR D1, the storage spike accepted); the BLAKE3 payload hash and FLAC's checksum for cross-format matching (Q8: the user's answer, and V2.0 REQ's T4 decisions, CR lines 972 to 976); the `cp1` time origin (V2.0 REQ's C7 decision 1, CR line 993: the plain decode with Crate's own cut, trusting the LAME, Lavc or Lavf delay); no music file is ever deleted, moved, renamed or written (the user's hard rule); Harvesta 1 data is migrated read-only (CR D11 restates the user's rule; how this fits "every Harvesta version reads" was settled by U2, section 7A.7).
- **Proposed:** the record model, the three hash levels, the section rules, the file form, the request shapes above, performance-mode routing and `FoldIn` (7.3a).
- **Open:** whether the library service becomes its own process (V3-010, Crate across machines, points that way); the remaining CR 9.2 and 9.3 questions.

---

## 7A. P8: Shared, versioned files (skins, mappings, settings, layouts)

### 7A.1 Purpose

The user locked this on 15 Nov (ROADMAP "Product by product, one timeline", "Locked" item 4): "Skins, controller mappings, settings and library data are files in one shared, versioned format that every Harvesta version reads." This section gives that rule a protocol: the file kinds, one header, the version rule, how files are read when newer or older, how they migrate and how they are checked. Library data itself stays in P6 (SQLite plus the `.cprec` file form); this section covers the rest and gives the `.cprec` family the same header rule. **Status: the rule is decided; everything below is proposed** (review F2, blocker; F28).

### 7A.2 File kinds and who writes them

| Kind | Form | First user | Who writes it | Who reads it |
|---|---|---|---|---|
| `harvesta.skin` | A folder with `skin.json`, picture layers (PNG or WebP) and a placement list: each control's id, rectangle, kind and layer per state (HV-111 item 1) | HV-111 "skins as files" (1.1); the three Vinyl mode skins of HV-108 (specs/hv108-vinyl-mode.md section 2a) | Skin authors. Harvesta never writes a built-in skin. User skins live in `%APPDATA%\Harvesta\skins` (HV-111 item 2) | Harvesta 1.1 onwards, Harvesta 2, the suite's tools |
| `harvesta.tokens` | `tokens.json`: the colour, type, spacing and radius tokens of design-system-note.md. A skin may refer to tokens by name instead of fixed colours (skin 2 does) | design-system-note.md; skin 2 of HV-108 | The design owner (the Harvesta lane). Checked against `widgets.rs` and `fc.py` by a test | Harvesta, Crate, the Console, every suite tool (the one-look rule) |
| `harvesta.mapping` | `mapping.json`: a neutral mapping table (control id, kind, the command it sends, layers, LEDs), with an optional Luau script beside it (P4) | the X1 MK1 and DB2 mappings; the Mixtrack Pro FX (HV-083) | Harvesta's mapping screens, and the importers (Traktor TSI, Mixxx XML, VirtualDJ XML), which convert into this kind, never into their own | Harvesta, the script host |
| `harvesta.settings` | `settings.json`, one per laptop | today's settings | Harvesta's settings screen only | Harvesta |
| `harvesta.layout` | `layout.json`: deck count, panels, the chosen skin per mode, and block states saved with a layout (P3) | the layout selector; Vinyl mode | Harvesta | Harvesta |
| `combine.replay` | Plain text, one event per line (K1) | V2-087 tests | Test tools | The test bench |
| `combine.record`, `.list`, `.library` | `.cprec`, `.cplist`, `.cplib` (CR 4.5) | Crate export and import | Crate | Crate, Harvesta, other laptops |

One writer per kind, as above. A kind's schema document names its owner. For skins that is specs/skin-format.md, which HV-111 writes; it must use the header and rules below.

### 7A.3 The common header

Every file (for a folder, its manifest) starts with the same fields. JSON files carry them as the first keys; a plain-text file carries them on its first line.

```json
{
  "kind": "harvesta.skin",
  "format_version": "1.0",
  "min_reader": "1.0",
  "written_by": "Harvesta 1.1.0",
  "id": "harvesta.vinyl.records-only",
  "content_version": "1.0.3",
  "...": "the kind's own fields"
}
```

- `kind`: one of the kinds above. A reader refuses a kind it does not know.
- `format_version`: `major.minor` of the format, not of the app. Minor = additions only: new optional fields with a stated default. Major = a change of meaning, a removed field or a new required field.
- `min_reader`: the oldest format version that can still read this file safely. Usually the same major with minor 0.
- `content_version`: the author's own version of this skin or mapping (HV-111's "skin version"). It has no effect on reading.

### 7A.4 Reading newer and older files

| File's format, against the reader | What the reader does |
|---|---|
| Same | Read it |
| Older minor or older major | Read it. Missing fields take their defaults. A major step runs the migration (7A.5) in memory. The file on disk is rewritten in the new version only when the user saves, and the old file is kept once as `<name>.v<major>.bak` |
| Newer minor, `min_reader` met | Read it. Unknown fields are ignored but kept byte for byte if the file is rewritten (as CR does for unknown sections). A plain note says the file is from a newer Harvesta |
| Newer major, or `min_reader` not met | Refuse with a plain message (`FormatTooNew`). Use the built-in default (HV-111 item 2). Never overwrite the file |
| Broken file or failed check | Refuse with a plain message (`BadFile`), naming the first fault. Use the built-in default |

So a newer file never breaks an older Harvesta: it is either read in part, safely, or refused with a message and a working default.

### 7A.5 Migration

- One migration function per major step (1 to 2, 2 to 3), chained. Never a jump that skips a step.
- Every past format version keeps a stored test file. The tests read each one with the current reader, and the result must match a stored expected form.
- Migration never runs in performance mode. The gig app reads older files in memory only and writes nothing back.
- Before a rewrite, the old file is kept (7A.4). Nothing is deleted.
- No downgrade writer: an older Harvesta is never handed a file written down for it. U2 chose forward only (7A.7), so this rule stands.

### 7A.6 Validation

- Each kind and format version has a JSON Schema, published with its format document (for skins, specs/skin-format.md).
- The loader checks the schema, then the references: layer files exist, control ids are known for the layout, command names are in the API manifest (mappings), token names exist (skins that use tokens).
- Limits keep a file inside the Yoga's budget: file size, image sizes and layer count per skin (HV-111 item 5). Over a limit is `BadFile`.
- A file is used whole or not at all. A failed check never half-applies a skin or mapping.
- Loading and checking run off the audio thread, once. Switching skins never stops the audio (HV-111 item 4; HV-108 decision S2).

### 7A.7 Decided 16 Nov (user), U2: what does "every Harvesta version reads" cover?

The user, verbatim: "i agree with 1, 2 and 3." (ROADMAP decisions register, 16 Nov: "(2) Harvesta 1.x does not read 2.x files; only 2.x reads 1.x files.")
- Chosen: **forward only**. 2.x and later read every 1.x file. A 1.x build refuses a newer major with a plain message and uses its default.
- Considered and not chosen: both ways (1.x reading 2.x files). It would have needed 1.x readers kept up to date after 1.x closes, and a way back for P6's one-way migration of Harvesta 1 data.
- Keep each format at major 1 for as long as possible, with the minor-version rule on top, so a 1.x build in fact reads most 2.x files in part. 7A.4, 7A.5 and the token file (design-system-note.md) now take their final form from this.

---

## 8. P7: Combine Link (reserved for v3)

### 8.1 Purpose and status

The wired connection between laptops: clock, time-stamped commands and state, and audio (NAMES; MOD "Interfaces"). It is v3. Nothing of it is built in v2. This section lists only what v2 must not break, so that v3 adds a transport and not a redesign (ARCH section 17: "each stage adds a transport, not a rewrite").

### 8.2 What is already said about it (for orientation, not decisions for v2)

Two connections per module: a reliable one for what exists and its state, and a fast lossy one for what is happening now (the user, ARCH 11; BL2 V2-063). Reliable: the same WebSocket as the local door, now on the local network, pairing mandatory, TLS outside a private wired network (API 2.3; BL3 V3-008). Fast: UDP, OSC-style controls and a time-stamped clock and levels feed. Live performance is always on a wired switch, never Wi-Fi (the user, ARCH 17, decided). Live audio between machines later, wired only, AES67 (ARCH 11).

### 8.3 Constraints v2 must not break

| # | Constraint | Where v2 honours it |
|---|---|---|
| L1 | Every screen is a client, even on the same laptop | P1, P2: screens hold no mutable engine (S1 5.6); the Console uses the local door (P5) |
| L2 | A "user" exists from day one | `Source` carries `user` and `machine` (1.2, 2.4), constants in v2 (ARCH 17 rule 2). **Decided** (O16, by the main chat from V3.0 planning's answer). S1's envelope is to be updated to match |
| L3 | Inputs are components | P3: decks, sound card inputs and the stream-input block are all sources in the graph (TS rule 5; ARCH 17 rule 3) |
| L4 | Commands carry time | P1: `When` and `EngineTime` on every command; "now" is a form of time, not its absence. Future times tens of milliseconds ahead are accepted, and a later "now" never replaces them (2.5 coalescing rule) |
| L5 | A Link-compatible clock | P1 2.5: `rusty_link`, task T11, stage 2 (S1 6.3; ARCH 17 rule 5; decided 16 Nov) |
| L6 | The clock domain is named in every time | Section 1.1 `ClockDomain` (S1R D7); a remote laptop's clock is another domain, converted by the stream-input block (TS rule 5) |
| L7 | No meaning lives in a transport | P5: a door adds framing, authentication and encoding only (API 1.2) |
| L8 | Pairing and per-client scopes exist before any network door; scopes can group into roles | P5 6.3 |
| L9 | Commands are serialisable at the API level; internal messages are not | P1 2.4, S1R D6 |
| L10 | Continuous controls are latest-value-wins; must-arrive commands are acknowledged | P1 2.5; IR-164 "state changes repeat until acknowledged" |
| L11 | Plug-in formats never cross the wire | P3 4.3 |
| L12 | Record identity is a stable uid with fingerprints, so a record means the same song on two laptops | P6 7.4 (CR D5; V3-010) |
| L13 | Audio devices and cue outputs are a list (a list of one in v2) | P2 3.4 `devices`, `outputs` (fixed-capacity lists) |
| L14 | The tempo map can hold ramps | P1 1.1 "Tempo map shape" |
| L15 | The engine is repeatable; commands carry hand-input and do-not-record flags and stable control ids | P1 1.1 "Repeatability" (our own blocks only, review F16), 1.2 `ControlId`, 2.4 `CmdFlags` |
| L16 | Library edits carry user, machine and time | P6 7.4 |
| L17 | With no session on, there is no network | P5: no network door in v2; Link code runs only when switched on (2.5) |
| L18 | Every EngineTime traces to a machine | P1 1.2 `MachineId`; a remote `ClockDomain` names its laptop (v3) |

---

## 9. Open decisions, in one list

| ID | Question | Protocol | Source | Who |
|---|---|---|---|---|
| O1 | Which position does a playhead-reading handler use (audio thread, except absolute seeks)? Behaviour change for cue, loops, QUANT jump, SYNC, Flux | P1 | S1 5.10, D1; S1R D1 | Dev, then the user hears it |
| O2 | Several producer threads: lock first, then rings per client? | P1 | S1 D2; S1R D2 | Team, after E2 on the Yoga |
| O3 | E2 on the Yoga (about 65 minutes, idle machine), plus variant B re-run with the real `RtCmd` slot size | P1 | EXP; review F3 | Packaging schedules |
| O4 | Ableton Link in stage 1 or stage 2 | P1 | S1 U4 | **Decided 16 Nov (user): stage 2** (U3, 2.5) |
| O5 | API 0.1 preview at stage 1, 1.0 at stage 2 | P1, P5 | S1 U5 | Team decision (review section 3); recommended as written |
| O6 | One beat tick (1/960) for the whole API, as Trellis uses | P1 | TR 2.2; proposed here | Team |
| O7 | Snapshot fan-out to several readers (a v3 dependency) | P2 | S1R D2 note; addendum | Team |
| O8 | Which events are must-arrive; dump format; overload clear time | P2 | API 1.8; IR-048 | Team |
| O9 | Close E1: a real latency, screens (with the user present), the Yoga soak, the parameter cost on the Yoga at 1 to 3 changes per block. The independent plug-in is done (Surge XT) | P3 | EXP addendum | Packaging schedules |
| O10 | Worker-process audio path for outside plug-ins; VST3 adapter design | P3 | BL2 V2-073 | Team |
| O11 | ~~Adopt the K1 surface and the all-or-nothing rule into V2-087~~ **Decided:** V2-087 "Rules adopted" (BL2) | P4 | K1; BL2 V2-087 | Closed |
| O12 | Manifest format (our JSON plus JSON Schema, or OpenRPC) | P5 | API 1.6 | Team |
| O13 | Is perform mode the same switch as the Package Manager's gig lock? | P5 | API 1.7 rule 6 | **Decided 16 Nov (user): one switch, Gig mode** (U4, 6.6) |
| O14 | Assistant: analysis jobs without a yes? What leaves the laptop? No live control in v2? | P5 | API 3.2, 3.3 | **Decided 16 Nov (user): (a) jobs without a yes, never in Gig mode; (b) nothing leaves without a yes; (c) no live control** (U5, 6.6) |
| O15 | ~~`audio_hash` over the payload or over decoded audio (CR Q8)~~ **Decided:** the payload hash (user's Q8 answer; CR line 974) | P6 | CR 2.2 | Closed |
| O16 | ~~A `user` field in the command source before API 1.0~~ **Decided** by the main chat from V3.0 planning's answer: `user` and `machine`, constants in v2 | P1, P7 | ARCH 17 rule 2; addendum | Closed |
| O17 | What "every Harvesta version reads" covers for the shared files | P8 | ROADMAP "Locked" item 4 | **Decided 16 Nov (user): forward only** (U2, 7A.7) |
| O18 | `param_cap`, the ramp length and the storm thresholds, from the Yoga measurement | P3 | 4.4a; EXP addendum | Team, after the Yoga run |
| O19 | M2 control-to-sound on the Yoga, for the mapped-control budget | P1, P4 | review F10 | Packaging schedules |

---

## 10. Check against the five backbone rules

| Rule | Where this spec makes it true | Gap |
|---|---|---|
| 1. One state, changed only by commands | P1 dispatcher is the only way in; P5 doors and P4 scripts end there; screens get `&Engine` (S1 5.6); build check "no back door" (S1 7.8) | Stage 1a keeps the old mirror on purpose; the rule holds only from stage 1b onwards, family by family |
| 2. One timeline, every event time-stamped | `EngineTime` with domain and epoch; `When` on every command; events carry `at` and `beat`; controller input carries `DeviceTime` | Controller events reach scripts unstamped today (K1 finding 5); the tempo map has one entry in stage 1 |
| 3. Block graph with delay compensation | P3 graph, latency extension, per-block budget, parameter delivery rule (4.4a) | Latency not yet tested with a real plug-in (E1 item 5); parameter cost not yet measured on the Yoga |
| 4. Message boundaries between parts | P1 queue, P2 snapshot, P4 channels, P6 library service, P3 worker process; E2 shows no added cost on the mini PC | Yoga numbers missing |
| 5. One stream-input block | Named in P3 as a source kind and in P7 (L3, L6) | Not specified here: no v2 protocol needs it before a second sound card (stage 10) |


## Addendum, 15 Nov: V3.0 planning's check of P7

**Folded in (review F7).** Each item below now lives in the body: L2 and O16 in 1.2, 2.4 and 8.3 (decided); L4 in 2.5; L8 in 6.3; O7 in 3.8; L13 in 3.4; L14 and L15 in 1.1, 1.2 and 2.4; L16 in 7.4; L17 and L18 in 8.3. The text is kept below as the record of what V3.0 planning said.

V3.0 planning checked L1 to L12 against V3-001 to V3-010 and the v3 parts of V2-061 to V2-065 and V2-069. All twelve hold.

Notes on four of them:
- **L2:** v3 also needs the source machine, not only the user (see O16).
- **L4:** `When` must accept future times tens of milliseconds ahead, for the stage delay, and later commands must not cancel them.
- **L8:** client scopes must be able to group into roles: master, DJ and watch.
- **O7:** snapshot fan-out to several readers is a v3 dependency (remote screens and the lighting feed), not a nice-to-have.

Proposed additions (status: proposed):
- **L13. Audio devices and cue outputs are a list.** v2 may have exactly one, but as a list of one. (V3-001, V2-062)
- **L14. The tempo map can hold ramps,** not only steps, for the master tempo Glide. Stage 1 keeps one entry, but its shape isn't fixed to a step.
- **L15. The engine is repeatable.** It never reads the wall clock in the audio path, and randomness is seeded. Commands carry a hand-input flag, a do-not-record flag (as CLAP's IS_LIVE and DONT_RECORD) and stable control ids. (V2-065; this also helps offline rendering)
- **L16. Library edits carry source and time:** user, machine and time on every change. This lets the two-way form of V3-010 merge changes later. Paths are never identity (L12), and songs are never deleted, moved or renamed.
- **L17. With no session on, there is no network.** No network door opens and no Link code runs, so Harvesta behaves exactly as v2.
- **L18. Every EngineTime traces to a machine.** A remote clock domain names the laptop it came from.

**O16, answered by v3:** put `user` in `Source` before API 1.0, with a `machine` (origin) id next to it. Both can be constants in v2.

---

## Review fixes (15 Nov)

Findings from [bench-gate-review.md](bench-gate-review.md), section 2.

| Finding | What changed |
|---|---|
| F1 (blocker) | New 4.4a, the parameter delivery rule: coalesce per block instance, a cap per block with the rest carried, engine smoothing only where the block lacks it, parameter cost measured and reported in `Health`, and a "parameter storm" state that throttles and never mutes. Cites E1's Surge XT result. 4.3, 4.4 "State", 4.5, 4.7 and 4.8 corrected to the Surge result |
| F2 (blocker) | New section 7A, P8 shared files: kinds and writers, a common header, reading newer and older versions, migration, validation. U2 marked "open: user decision". Row added to section 0 |
| F3 | `Stamped` stays off the audio thread; new fixed-size `RtCmd`; flight recorder keeps `RtCmd`; E2 re-run with the real slot size added (2.4, 3.4, O3) |
| F4 | One program-wide panic rule (2.7); 5.7 and 4.7 point to it |
| F5 | Source class follows where the input came from; priority is per-control ownership in the engine; `NotOwner` added (1.2, 5.2, 5.5) |
| F6 | `Relative` rate class (summed); coalescing only same target, same source, same block (2.5) |
| F7 | Addendum folded into 1.1, 1.2, 2.4, 3.4, 6.3, 7.4 and 8.3; decks, devices and outputs are lists; O16 decided |
| F8 | New 7.3a: performance-mode writes go to `session.db`, never wait on `crate.db`; `FoldIn` job and its conflict reply |
| F9 | One status rule (header marks); CLAP is "agreed direction, if E1 closes"; BLAKE3 cites V2.0 REQ's T4 decisions and the user's Q8 answer |
| F10 | Mapped-control delay budget in 2.5 and 5.3; M2 on the Yoga as O19 |
| F11 | Isolation rule in 4.2: only our own tree in process; outside plug-ins in the worker, test builds only before stage 8 |
| F12 | V2-087 rules, Q8, cp1 and "the mdat boxes" marked decided with sources (5.3, 7.4, 7.7, O11, O15) |
| F13 | `Event` carries `beat` (3.4) |
| F14 | Beat-based commands re-resolved at a reopen; only absolute-frame commands dropped, with one event (2.5) |
| F15 | Snapshot uses fixed-capacity lists (3.4) |
| F16 | Repeatability limited to our own blocks; `repeatable` in `BlockDesc` (1.1, 4.4) |
| F17 | One error list including `UnknownPath` and the library codes; JSON-RPC mapping (1.3) |
| F18 | `DeviceTime`: performance-counter microseconds, with the conversion to `EngineTime` (1.1) |
| U2 to U5 | Marked "open: user decision" with options and a recommendation: U2 in 7A.7, U3 in 2.5, U4 and U5 in 6.6 |
| F36 | Not in this file: the ROADMAP clean-up is for the main chat |
| 16 Nov | 16 Nov: U1-U5 decided by the user |
