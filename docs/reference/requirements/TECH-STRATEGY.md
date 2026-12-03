# Combine Pro: technical strategy towards the v3 picture

> **Order of work (13 Nov 2026):** the single roadmap is [ROADMAP.md](ROADMAP.md). Any other order of work in this file (steps, releases R1 to R4, slices) is history.

V2 planning, 13 Nov 2026. Written at the user's direction: "focus on the technical development and the approach to develop on the v3 final picture ... the one combined backbone tool that rules them all, the one product that conquers all DJ platforms." Names as in [NAMES-v2.md](NAMES-v2.md). This is a strategy proposal: nothing here is built, and the claims about other products are from general knowledge, not from a fresh survey.

## 1. Where the win is

Every DJ platform today is a closed, single-user program tied to its maker's hardware or library. Combine Pro wins by being the opposite, in five places none of them covers together:

| Edge | What it means | What it needs technically |
|---|---|---|
| A backbone, not an app | Decks, effects and instruments are blocks; anyone's instrument can be a deck | The block graph, the Kit, the plugin adapter |
| One clock, many players | Several people and laptops in one mix | The command, state and clock core; Combine Link |
| Any hardware | No controller or mixer lock-in | A device layer with mappings, and importers for other apps' mappings |
| Any library | Arrive with your rekordbox, Traktor or Serato library and leave with it | Crate importers and exporters, club USB export included |
| The performance as data | Record, replay, edit and render what was played | Deterministic engine, time-stamped commands |

But it only gets to compete on these after it matches the basics the others are good at: sound that never drops, tight sync and grids, clean key lock, a library that stays fast at 100,000 tracks, and wide controller support.

## 2. The backbone: five decisions everything else hangs on

**Accepted by the user, 13 Nov 2026.**

These are the parts that are cheap to get right first and very expensive to change later. v2 builds them even though only v3 shows them off.

1. **One state, changed only by commands.** The engine holds the single true state of everything. Screens, controllers, scripts and other laptops are all clients: they send commands and receive state. Nothing changes any other way. This one rule gives undo, performance capture, scripting, automated tests, several windows, several users and network sessions.
2. **One timeline.** Every event carries a time in samples and in beats against the engine clock, with a tempo map. Commands say when, not "now". The clock is Ableton Link compatible. Each output reports its delay.
3. **A graph of blocks with delay compensation.** The fixed signal path becomes a graph: sources, slots, buses, outputs. The engine works out each path's delay and lines the paths up (a plugin that adds 10 ms must not put one deck 10 ms late). Blocks are spread across processor cores, each with a time budget.
4. **Message boundaries between parts, from the start.** Engine, screens, plugin workers and analysis talk only by messages, even while they still live in one program. Moving a part to its own process, or to another laptop, is then a change of transport, not of design.
5. **One stream-input block.** A block that takes audio arriving on a different clock and locks it to the engine by fine resampling. The same block serves a second sound card (two people on one laptop), another laptop over Combine Link, and one day the bridge to other apps.

## 3. What is technically missing today

| Area | Gap | Why it matters |
|---|---|---|
| Engine | No graph, no delay compensation, no multi-core scheduling; the mirror between screen and audio is hand-written | Blocks, plugins and the Console all need it |
| State | No single state tree or versioned command format | Capture, sessions and the Kit depend on it |
| Sound card layer | One device at a time; Windows ASIO focus | Two users, network inputs; and macOS, where most DJs are |
| Platform | Windows only | The engine and the Kit should stay free of Windows-only code so a Mac build is possible later |
| Devices | X1 and DB2 specific; no general device layer; no import of other apps' mappings | Controller breadth is the competitors' moat |
| Library | No fingerprint identity yet; no exporters; no club USB export | Switching cost in and out is the adoption lever |
| Sound quality | Time-stretch, stems and analysis are "good"; the stem model is private-use only; 410 lines are rebuilt from Traktor's code | These must be clean and as good as the best before any public claim |
| Proof | No latency rig, no per-block processor meter, no record of what happened before a glitch | "Never stops the music" has to be measurable |
| Compatibility | No versioning for the Kit's contract, block state or saved sessions | Modules built at different times must keep working |
| Screens | One toolkit, one window, no designs for the Console, Crate or the Package Manager | Module-drawn screens and several windows need a decided approach |

One constraint follows from the goal itself: a product that is to reach other DJs has to be distributable. So the engine and the Kit stay clean (no code that must stay private, nothing rebuilt from another product), and anything that can't be distributed lives in an optional block.

## 4. The approach: design for v3, build in slices

Not layer by layer, and not feature by feature. Each slice is a thin cut through the whole backbone that ends in something measurable, and each one retires a risk that v3 depends on.

| Slice | What is built | What it proves | Gate |
|---|---|---|---|
| 0 | Harvesta 1 finished | The basics | The 3-hour gig, no gaps |
| 1 | Command, state and clock core; the engine behind a message boundary; Harvesta running on it unchanged | Decision 1, 2 and 4 | All existing tests pass; no added delay; same processor load |
| 2 | A second client that only watches (a Console window on another monitor) | Several clients on one state | Both screens agree within one frame, for an hour |
| 3 | The block graph with delay compensation; the Kit's contract; one block of ours (the drum machine deck) | Decision 3 and the Kit | Paths line up to the sample; block inside its time budget on the Yoga |
| 4 | The plugin adapter with one outside plugin in a worker | Hosting someone else's code safely | Killing the worker never interrupts the sound |
| 5 | The stream-input block with a second sound card | Decision 5 | One hour, no clicks, drift held |
| 6 | Combine Link between two laptops: clock, commands, one stream | The v3 core | Measured delay and jitter inside a set budget on a wired switch |
| 7 | Sessions: users, roles, master controls, three DJs | v3 | The three-DJ rehearsal |

Slices 1, 2, 5 and 6 are the backbone and carry most of the risk. Harvesta 2's features, Crate, the Package Manager and the new instruments are built on top and can be scheduled around them.

Standing practices from slice 1 on: every slice ships with its measurement; a flight recorder keeps the last minute of commands and timings on any glitch; an offline run of the engine gives repeatable sound tests; processor budgets are checked on the lowest-spec laptop.

## 5. What the finished thing looks like

```
 Clients      Harvesta · Crate · Console · controllers · scripts · other laptops
                 |  commands up, state down, all time-stamped
 Session      one state · one command list · one clock          (Combine Link carries this between laptops)
                 |
 Engine       graph of blocks · delay compensation · scheduler across cores
                 |
 Blocks       ours (CLAP contract) · outside plugins (in workers) · stream inputs
                 |
 Devices      sound cards · MIDI and HID · network
 
 Data         Crate's store: tracks, recordings, sounds, analysis
 Delivery     Combine Kit (build) · Combine Package Manager (install and update)
```

## 6. Decisions this strategy needs next

1. ~~Accept the five backbone decisions~~ **Accepted, user 13 Nov:** "Accept them". The five decisions in section 2 are the rules for the Combine Pro repository.
2. ~~Slices as the way of working~~ **Accepted, user 13 Nov:** "slices yes." Slice 1 is the first work after the gig.
3. ~~Clean and portable engine and Kit~~ **Decided otherwise, user 13 Nov, verbatim:** "keep the project closed for now, and dont change the code, i will remedy all issues as we progress to public in 2 years." So the project stays closed and private, nothing is cleaned up or restructured for this now, and the earlier decisions stand (open-source code built in, GPL included). Going public is a horizon of about two years (around November 2028), and the user will deal with the issues on the way. Section 7 keeps the list of what will need remedy, so nothing is forgotten.
4. ~~Which experiments~~ **Agreed, user 13 Nov:** "agree." The three experiments run before slice 1: (a) a CLAP block hosted from our code; (b) the engine behind a message boundary, measured for added delay; (c) two laptops on a cable, measured for delay and drift. They are small, throw-away tests in their own folder, not changes to Harvesta 1's code, and they wait until Harvesta 1's gig work allows.

## 7. To remedy before going public (kept as a list, no work now)

The user's decision: closed for now, remedy on the way to public in about two years. What is known today:

| Item | Why it matters for a public release |
|---|---|
| GPL code built into the engine or modules | A public release would then have to be GPL too, or the code replaced or moved to optional blocks |
| `orig_dsp.rs` (EQ, limiter and a filter rebuilt from Traktor's code) | Must be replaced with our own before anything public |
| Stem separation model weights (HV-081) | Private use only; needs a model that may be distributed |
| The Traktor-matched look of Harvesta 1 | Needs its own look, or a legal check |
| Names | No trademark checked (Trellis included); "Crate" is crowded; "Combine Link" sits close to Ableton's "Link" |
| Windows only | Most DJs use Macs; the engine and Kit are not yet kept free of Windows-only code |
| Bundled sounds, kits and fonts | Each needs a licence that allows distribution |
| Chromaprint (LGPL), proposed for Crate's acoustic fingerprint (specs/crate-record.md) | Fine privately; a public build must link it so it can be replaced, or use another fingerprint |
| Other products' formats (rekordbox, Serato, Traktor libraries; Pioneer protocols) | Use documented facts only; review each before public |

New items are added here as they appear, so the remedy work can be sized when the time comes.

## 8. Measurements owed, and the user's OK to use the Yoga (13 Nov)

The user, verbatim: "for the performance and the delay numbers. You're free to use the Yoga to do any testing". The validation passes left these numbers with no trustworthy source; each needs a small test program and a run on the Yoga (and a second laptop where noted). They are measurements only: no change to Harvesta 1's code or settings, and scheduled so they do not collide with Harvesta 1's own test windows.

| # | Measurement | Why | Needs |
|---|---|---|---|
| M1 | Delay and processor cost of the three time-stretch engines (Signalsmith, in use today; Bungee; Rubber Band R3) at -30, -10, +10 and +30 % | No engine has an official delay figure; the 186 ms quoted for Bungee has no measurement behind it | A small stretch test program; the Yoga |
| M2 | Control-to-sound delay on the Yoga: from a controller move to the sound changing, through the DB2 | No published figure exists for current Windows; sets the budget for everything live | A loopback recording; the Yoga, an X1, the DB2 |
| M3 | Processor budget: four decks with stems and effects, then the head-room left for more decks and instruments | Decks 5 to 8 and instruments have no measured budget | Harvesta 1 as it is; the Yoga |
| E1 | Host one CLAP block from our code | Is CLAP hosting from Rust solid enough | A throw-away test program; any machine, then the Yoga |
| E2 | The engine behind a message boundary: added delay | Backbone decision 4 | A throw-away test program; the Yoga |
| E3 | Two laptops on a cable: delay and drift | Combine Link's budget (v3) | The Yoga and a second laptop, one cable |
| M5 | What the Xone:DB2 sends as MIDI: move each EQ, fader and knob with a MIDI monitor running | If its EQ and faders send MIDI, Trellis can record them from the DB2 itself | A MIDI monitor; the Yoga and the DB2 |
| M6 | Luau scripting test: start-up and memory per script, call cost, 1000 controller events per second, worst pause; repeated with Lua 5.4 | Confirms the scripting language before it is built in | A throw-away test program; the Yoga |
| M4 | An unsigned program started from a USB stick under the gig laptop's real Windows Defender settings | The Package Manager's offline bundles (stage 9) | The gig laptop; later |

**Scheduling (Harvesta-Reqs, 13 Nov):** M1 to M3 and E1 to E3 are with Dev, to run on the Yoga after the rc.42 checks, in the window while Dev rebuilds HV-092 on the mini PC (about 3 to 3.5 days) and the Yoga is otherwise idle; any Harvesta 1 window takes priority. Dev's rules: test programs in their own private folder (never app/, tools/ or release.ps1); Harvesta 1's settings and installed build untouched; no restarts without the user's OK; existing cables only (if M2 or E3 needs a cable we don't have, it is reported as blocked). Results come to this session.

**A limit on building open-source code in (found by validation, 13 Nov).** Mixxx's own licence files say GPL version 2, without "or later". Code under GPL 2 only cannot be combined in one program with code under GPL 3 only (Snapcast is GPL 3) or Apache 2.0. Rubber Band and Ableton Link are GPL 2 "or later" and combine either way. So before Mixxx code and GPL 3 code are both built into Combine Pro, each Mixxx file's licence header has to be checked. This matters even for a private build that is never handed on, as a matter of keeping the option to share it later.

**First result in (M3, Dev on the Yoga, 13 Nov; reference/handoff/yoga-v2-measurements.md on the rc37-integration branch, commit 39aab05).** Harvesta 1 (rc.41/rc.42 copy), ASIO, DB2, 48 kHz, 512 frames (10.7 ms period), the audio thread on one core:
- Without key lock, four stem decks use about 9.4 % of that one core on average (worst single callback 2.7 ms); memory is the bigger cost, about 115 to 150 MB per stem deck (1.1 GB for four).
- With key lock on (deck A at +4 %, the rest synced), the cost is roughly 1 ms of each period per stem deck: two decks 21 %, three 32 %, four 42 % on average, and four decks miss deadlines (38 late callbacks, a worst single callback of 16 ms, longer than the 10.7 ms period).
- Meaning for v2: one audio thread cannot carry four key-locked stem decks on the low-spec target, let alone decks 5 to 8 and instruments. Spreading blocks across processor cores (backbone decision 3, roadmap stage 5) is required, not optional, and the time-stretch engine choice (M1) matters for cost as well as sound. In v1 the same finding is logged as HV-094 (multi-core key lock).
- Still to come: M1, M2, E1, E2, E3, M6 (Luau). M5 (DB2 MIDI) waits for the user, who must move the DB2's controls by hand.

**M6 result (14 Nov, mini PC, DEV2):** Luau passes every check; see specs/m6-lua-results.md and V2-087. Yoga run to come.

**Vendor agreement (user, 15 Nov).** The user reports a settlement, reached by their General Counsel with the software vendors engaged, covering use of those vendors' demo and example software for learning, understanding how it works, hardening tests and building a new tool from it, with an obligation to send code back to those vendors. Planning consequence: a send-back step is added to delivery (what code goes to which vendor, when and in what form), to be specified once the user lists the vendors, products and terms. Update 15 Nov: agreements with Native Instruments, AlphaTheta, Serato and Mixxx, each separate, managed by the contract manager and General Counsel; no other vendors approached yet. What vendor-derived code goes into the build, and the send-back proposal: specs/vendor-code-review.md.
