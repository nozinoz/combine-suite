# Combine Pro V2.0: use cases and module charters

> **Order of work (13 Nov 2026):** the single roadmap is [ROADMAP.md](ROADMAP.md). Any other order of work in this file (steps, releases R1 to R4, slices) is history.

> **Names and current picture (13 Nov 2026):** the agreed names are in [NAMES-v2.md](NAMES-v2.md) (family: Combine Pro; parts: Combine Engine, Harvesta, Crate, Combine Kit, Combine Package Manager, Combine Console, Combine Link; design words: module, block, deck, setup, rig). Older wording below is kept where it quotes the user or records history; NAMES-v2.md note 3 maps it.

Reqs, 13 Nov 2026. Draft for the user to decide on; nothing here is built.

The user: "this project has the ability to expand and conflate ideas for one module into ideas for the whole project. So we need to be very careful about releasing modules and what the capabilities are of each module." This file is the guard: each module has a written charter, and each release says exactly what it can do.

## Tranches: v2 is one laptop and one user, v3 is many (user, 13 Nov, via Reqs)

The user, verbatim: "version 2 may need to be split into version 2 and version 3, with version 2 being all of the new features and additional features, really focused on single laptop, single user, with version 3 being multi-laptop, multi-user."

This file was written before that split. Read it with this map:

| Part of this file | Tranche |
|---|---|
| Rules; the simplicity rule | v2 and v3 |
| Modules: Engine, DJ module (with extensions), Crate | v2 |
| Module: Mix station; the audio, clock and session links | v3 (in v2 the engine has a console screen, V2-066, for one laptop) |
| Release R1 (solo), DJ module extensions, deck types and decks E to H | v2 |
| Releases R2 (two people on one laptop), R3 (two laptops), R4 (three DJs, broadcast) | v3 |
| Use case UC-1, master controls, which laptop is the core, session set-up | v3 |
| Mastering chain | v2 on one laptop (HV-090); on the core's mix in v3 |

Backlogs: [BACKLOG-v2.md](BACKLOG-v2.md) and [BACKLOG-v3.md](BACKLOG-v3.md). v2 is still built to the five rules of ARCHITECTURE-platform.md section 17, so v3 adds connections, not a rewrite.

## Rules

1. **Every idea is filed against one module** (or the Engine), never against "the project". If it touches two modules, it is split into one item per module plus the interface between them.
2. **Each module has a charter:** what it does, what it does not do, and what it talks to. Adding something a charter excludes needs the user's OK, and the charter is updated first.
3. **Modules talk only through the named interfaces** (section "Interfaces" below), never by reaching into each other's code or data.
4. **Each module is versioned and released on its own.** A release note lists its capabilities and its limits.
5. **Inside the DJ module, features are extensions.** Each one (stems, VST inserts, drum fill...) can be switched off, and the DJ module works without it. An extension ships when it is ready, not with a platform release.
6. **Every use case lists what is out of scope**, so it stays small.

## Use case UC-1: three DJs, one core

The user, verbatim: "I could have an instance on my laptop with my own DB2 controller and X1 controllers, and then a friend of mine can have his laptop with a Behringer controller, and someone else can have a Pioneer controller and a Pioneer mixer, essentially running on the Harvester, each of us running an instance of Harvester on each of our laptops, and each of the harvesters connect to an audio engine that then is the mixing station that brings everything together and can stream out to broadcast or to go to a PA system ... 3 DJs playing on their own laptops with their own mixers and with their own controllers, synced to one clock and synced to one audio output on the audio engine."

```
 DJ laptop 1                DJ laptop 2              DJ laptop 3
 DJ module + Crate          DJ module + Crate        DJ module + Crate
 DB2 + 2x X1                Behringer controller     Pioneer controller + mixer
 deck engine                deck engine              deck engine
      |  master out, clock in, program return           |
      +--------------- wired switch -------------------+
                           |
                   Core laptop: Mix station
                   mix engine: clock leader, one strip per DJ,
                   DJs mix themselves in, limiter / master
                     |                    |
                PA sound card        recording, broadcast
```

**In scope:** 2 or 3 DJ laptops, each with its own controllers and its own mixer (or none); one clock for everyone; each DJ's master sent to the core; the core mixes the DJs, masters and outputs to the PA, a recording, and later a broadcast stream. Wired network only (user decision, 13 Nov).

**Out of scope for UC-1:** Ableton, rekordbox or any other app on the network (V2-067 stays later); synth or other non-DJ modules; several users on one laptop (ARCHITECTURE-platform.md section 17, stage A); a shared library across laptops; remote control of another DJ's decks; Wi-Fi; lighting and video.

### How a DJ's sound reaches the core

Each DJ plays on their own laptop, through their own gear, exactly as they would alone. What goes to the core is that DJ's finished master:

| DJ's rig | Where the mix happens | What the DJ module sends to the core |
|---|---|---|
| Controller with internal mixing (the Behringer) | Inside the DJ module | Its own master output |
| External mixer that returns its master over USB (the DB2; many Pioneer DJM mixers) | In the hardware mixer | The mixer's master, read back from the mixer's USB inputs (for the DB2, USB inputs 1/2) |
| External mixer with no USB return | In the hardware mixer | Nothing over the network: the mixer's master is cabled into a line input on the core's sound card instead |

The sending is built into the DJ module (no extra program to install), and the core receives it as a strip. Because both ends are ours, this is much simpler than V2-067's third-party senders.

### Timing and mixing in

- **One clock.** The core leads; each DJ module locks its sync to it, so a DJ's tracks are in phase with whoever is playing. Each DJ's audio arrives with the same fixed stage delay, so the beats line up on the PA.
- **Program return.** The core sends its PA mix back to each DJ laptop, so the next DJ can hear what's playing (in their mixer or headphones). That return is late by about one round trip (tens of ms), so in UC-1 DJs match to the shared clock with sync, and match by ear only within their own decks.
- **Mixing in and out.** Every DJ is live all the time with their channel on the core fully up; each DJ brings themselves in or out with their own faders (see "Master controls" below).

### Controllers

Each laptop maps its own gear through the DJ module's controller setup (HV-085, V2-054): the X1s and the DB2 on yours, the Behringer and Pioneer gear on your friends'. Each needs a mapping, and some Pioneer gear uses its own protocol (HID), so each device is tested with its owner before a gig. No hardware is bought for this; friends bring their own.

## Modules

### Engine (one library, two roles)

- **Does:** the clock; decks, buses and insert slots (seam 2); real-time link to its screen; offline render; the network link (below). The same code runs in two roles: as the **deck engine** inside each DJ module, and as the **mix engine** in the Mix station.
- **Does not:** draw screens, own a library, know about specific controllers.
- **Talks to:** its host module through the command list (seam 4); other engines through the network link.

### DJ module (Harvesta 2)

- **Does:** Traktor-style decks, mixer, FX, sync, loops, cues, recording; internal or external mixing; its own controllers. Works fully alone with no core: this is the solo gig app. When a core is present: joins its clock, sends its master, receives the program return.
- **Extensions** (each optional, each with its own on/off setting): stems and per-stem FX, VST inserts, drum fill and build-up (V2-056), 3-band waveforms (V2-057), mix-in/out countdown (V2-033), performance capture (V2-065), and later ones.
- **Does not:** mix other DJs, master the PA, manage the library (it reads it), control another laptop.
- **Talks to:** its deck engine; Crate through the shared library database; the core through the network link.

### Crate (library and prep)

- **Does:** library, playlists, search, tags, prep, grids, analysis, imports, inbox (V2-001 and its items).
- **Does not:** play to the PA, run during a performance as a writer (the DJ module has priority, V2-001), share the library across the network in UC-1.
- **Talks to:** the DJ module through the shared library database on the same laptop. Tightly connected, but its own module.

### Mix station (the core)

- **Does:** leads the clock; one strip per connected DJ (name, meter, gain, fader, mute, connection status, delay); master chain (limiter first, mastering later); outputs to the PA sound card, a recording, later a broadcast stream; program return to each DJ; pairing of DJ laptops. Its screen is the mixing console (V2-066).
- **Does not:** play tracks, hold decks or a library, change anything on a DJ's laptop.
- **Talks to:** the mix engine; DJ modules through the network link.

## Interfaces (the only ways modules talk)

| Interface | Between | Carries |
|---|---|---|
| Command list | A module and its own engine | Every action, stamped with clock time (seam 4) |
| Library database | Crate and the DJ module, same laptop | Tracks, playlists, cues, grids; transactions only |
| Clock | Core and every DJ module | Tempo, beat and bar, Link-style |
| Audio link | DJ module to core, core to DJ module | DJ master in; program return out; uncompressed, time-stamped, wired |
| Session link | Core and every DJ module | Pairing, who is connected, status, must-arrive messages (reliable connection) |

## Releases, kept small

| Release | Modules | What it can do | Not yet |
|---|---|---|---|
| R1 | Engine, DJ module, Crate | Your solo gig on the new architecture: v1's parity, plus Crate. No network. | Any core, any network |
| R2 | + Mix station on the same laptop, users | Two people on one laptop: each with their own screen, controllers and headphone cue, two DJ module instances into one engine, the master controls window, each DJ mixing themselves in and out, limiter, PA out, recording | Any network |
| R3 | + network link | UC-1 with two laptops (yours and one friend's), wired: one clock, master controls synced across laptops, roles | Third DJ, broadcast, mastering chain |
| R4 | Mix station 2 | Three DJs, mastering chain, broadcast stream | |
| any time after R1 | DJ module extensions | Stems, VST, drum fill and others, one at a time | |

The first cheap test still comes early (V2-064): two laptops and one cable, measuring delay and drift, before R3 is built.

R2 limits: a second headphone cue needs a spare output pair (the DB2 gives one cue path), and two users means more load on one laptop, to be measured on the Yoga.

## Master controls: one shared window (user idea, 13 Nov)

The user: "a little window that can pop up saying master controls. So that while the master controls are shown on each laptop, they're actually directly connected and synced across all laptops, and control the master mix, which holds the time. Example would be if there's 3 DJs ... one of them can set to 130 beats per minute, and that changes the master control laptop, and everybody picks that up."

**How it works.** The master controls live in one place only: the core (the Mix station). Every DJ module shows a copy of them in a pop-up window. Moving a control on any laptop sends a command to the core; the core changes the real value and sends the new state to every laptop, so all the windows show the same thing within a few milliseconds. Nobody's window holds its own version, so they can't disagree. If two people move the same control at once, the last move wins and the other window follows.

**What is in the window (first version, kept small):**

| Control | What it does |
|---|---|
| Master tempo | The clock's BPM. A DJ types or nudges 130, and the core changes the clock. Every deck with SYNC on, on every laptop, follows. Decks without SYNC keep their own tempo. The change can glide over a few bars instead of jumping, so a playing track doesn't lurch. |
| DJ levels (view) | Each DJ's level arriving at the core, with a meter, so every DJ can see who is sounding. |
| Master level and limiter | PA volume and the limiter's ceiling. |
| Status | Who is connected, their delay, clock lock, and anything wrong. |

**No handover control: the DJs mix themselves in and out (user, 13 Nov, verbatim):** "you would bring the levels up on the three DJs at the master mix. But usually what would happen is that they will all be up. They will all be as high as they can go. So they're all playing live, and it's the DJ's responsibility to bring themselves into the mix or out." So:
- Each DJ has a channel fader on the core (the Mix station), set once at sound check and normally left fully up.
- Every DJ is live all the time. A DJ brings themselves in or out with their own gear: their mixer's channel faders or master on the DB2 or Pioneer, or the DJ module's own faders with internal mixing.
- The "On air" control proposed earlier is dropped.

What this needs:
- **Headroom at the core.** Three DJs fully up add together, so the core leaves room before the limiter and shows clipping per DJ.
- **Each DJ hears the whole mix** (the program return from the core) to bring themselves in on time, alongside their own headphone cue.
- **A safety mute per DJ** on their own laptop ("stop sending to the core"), for a mistake or a crash, without touching their mixer.

**Who may change things: roles.** Each laptop has a role, set at the core, and a DJ can be promoted or demoted at any time:
- **Master:** can change everything in the window.
- **DJ:** can see everything and can change only what the master has opened to DJs (for example tempo).
- **Watch:** sees, changes nothing.

A sensible default: any DJ can change tempo (the one leading the music at that moment does, by agreement); the DJ channel faders and the master level are the master's only. Ableton Link, which every other DJ app uses, lets anyone change tempo at any time; roles are the safer choice for a live party.

**The same window on one laptop.** With two people on one laptop (stage A), the window is the same, and the same commands go to the same engine, just without a network. So stage A builds and tests it first, and the network version only adds the connection.

## Decisions for the user

1. ~~UC-1 as the first multi-laptop target~~ **Decided, user 13 Nov, verbatim:** "I think we should do 2 people on the 1 laptop, and then do the 3GG setup as the next test." Two people on one laptop first; three DJs on their own laptops is the next test. Releases below are re-ordered.
2. ~~Master controls~~ **Approved, user 13 Nov:** "Approve". The window above (tempo, DJ levels, master level and limiter, status; no on-air control, DJs mix themselves in), roles (master, DJ, watch) and the defaults (any DJ can change tempo; DJ faders and master level are the master's only).
3. ~~Tempo changes~~ **Decided, user 13 Nov:** "Glide". A master tempo change glides over a few bars (length a setting, starting on the next bar), so synced decks on every laptop follow without a lurch.
4. ~~Broadcast~~ **Decided, user 13 Nov:** "With three-DJ release". Broadcast streaming ships in R4 with the three-DJ setup. Which kind of service (for example an Icecast server, or a platform such as Twitch or YouTube) is settled at R4 spec time.

## The simplicity rule (user, 13 Nov)

The user, verbatim: "I'd like to for this solution, the version 2, solution to be as simple as possible when it's installed. On one laptop and used by one person. It needs to feel like a single cohesive application. But at the same time, when multiple people instances, modules are activated, then it becomes powerful."

What that means for the design:
- **One install, one icon, one window.** The Engine, the Mix station, Crate and the network link are modules in the code, not separate programs the user sees. Solo, the app looks like a DJ app with a library.
- **Nothing about sessions shows until it is switched on.** No strips, roles, master controls or network settings for a solo user. Two entry points only: "Host a session" (this laptop becomes the core) and "Join a session".
- **Solo is the default and never depends on the rest.** Every multi-user part can be missing or broken and the solo gig still works.
- **Each added power is one switch**, and switching it off returns the app to how it was.

## What is missing (gap review, Reqs, 13 Nov)

Not designed yet. Ordered by how much each could hurt.

| # | Gap | Why it matters | Needed by |
|---|---|---|---|
| 1 | **Friends' copies are distribution.** Combine Pro was decided as personal and never distributed, which is what allowed GPL code to be built in, the private Demucs stem weights (HV-081) and the decompiled DSP. UC-1 puts the app on friends' laptops. | Giving a copy with GPL code inside means giving them the source too (allowed, but an obligation). The stem weights and the decompiled DSP must not be in a copy that leaves the user's hands. | Decide before R3 |
| 2 | **What happens when the core fails.** One laptop carries the whole PA. | A crash or a pulled cable is silence for the room. Needs: each DJ keeps playing locally, automatic reconnect without a click, and a plain fallback (one DJ's mixer cabled straight to the PA). | R3 |
| 3 | (direction set 13 Nov: one DJ's laptop hosts, PA through its mixer or straight from the core; see the section below) **Which laptop is the core.** A dedicated laptop, or one DJ's laptop hosting while they also play? | Changes the hardware needed and the "Host a session" design. Hosting on a DJ's own laptop is simplest, but that laptop's sound card must then also feed the PA. | R3 |
| 4 | **Two sound cards on one laptop (R2).** Two people on one laptop need two cue outputs, likely two devices (for example the DB2 plus another). | Windows ASIO drives one device at a time, and two devices run on separate clocks. Needs a tested answer before R2 is promised. | R2 |
| 5 | **Finding and joining a session.** How laptops find each other, pair and are named. | Without auto-discovery it is typing IP addresses, which breaks the simplicity rule. | R3 |
| 6 | **Same version everywhere.** | Laptops on different versions must refuse to connect with a clear message, not misbehave. Gig laptops are offline, so updates need a plan. | R3 |
| 7 | **Friends' music and gear.** Their libraries live in rekordbox or Traktor; their controllers need mappings. | Importers (V2-019) and the controller setup rework (V2-054, parked) become requirements for R3, not extras. | R3 |
| 8 | **Sync depends on good beat grids.** Mixing with others works through the shared clock, not by ear (the return mix is late). | A track with a wrong grid, or a DJ who doesn't use sync, can't lock to the others. Grid tools (V2-036) matter more than before. | R3 |
| 9 | **Measured numbers.** Every delay figure so far is an estimate. | The two-laptop cable test (V2-064) should happen before R3 is designed in detail. The mini PC, the Yoga and the Carbon are enough to test with. | Before R3 |
| 10 | **Recording.** Only "a recording" is listed. | The core could record each DJ separately as well as the mix, and keep one track list across all DJs. Cheap, and easy to forget. | R3/R4 |
| 11 | **Sizes and dates.** R1 to R4 have no effort estimates, and all of V2.0 waits for v1 parity. | No way yet to say when any of it arrives. | Planning |
| 12 | **One current picture.** ARCHITECTURE-platform.md has grown by additions; sections 7, 10, 13 and 17 are partly overtaken by later decisions. | A reader, or Dev, can pick up an outdated rule. Needs one clean rewrite. | Before Dev starts |

**Gap 1 closed (user decision, 13 Nov, verbatim): "My laptops only".** Combine Pro V2 runs only on the user's own laptops; no copy goes to anyone else. So "personal, never distributed" stands, and GPL code, the private stem weights and the rest stay allowed as decided. What it changes in UC-1:
- The three-DJ setup runs on the user's own machines (the mini PC, the Yoga and the Carbon are three). Friends play on those laptops, bringing their own controllers and mixers.
- Gap 7 changes shape: friends' controllers still need mappings (V2-054), and their music has to be brought onto the user's laptops for the session (copied in, with importers V2-019 for their cues and grids; the rule stands that songs are only ever added, never deleted, moved or renamed).
- Gap 6 (same version everywhere) gets easy: the user updates all their own laptops together.
- If friends' own laptops are ever wanted, that is a new decision (a clean build without the private parts).

## Which laptop is the core: the host and its mixer (user idea, 13 Nov; gap 3)

The user: "one of the three laptops can be the core ... the way to execute sound to the PA would be for that mixer to have one of its channels as the live feed ... If we use the DB2 as an example, we will play three channels. To DJ, and then one of the channels out of the four ... would be to the PA system or to the core for a mix ... we would have an easy way to pick, select, configure really quickly before the gig".

**The idea works, and it is the simplest set-up.** One DJ's laptop is the host. Its mixer is where everything finally comes together, and the mixer's own master output feeds the PA:

```
 DJ 2 laptop --+                      Host laptop (DJ 1) + DB2
 DJ 3 laptop --+-- wired switch -->   decks A, B, C  -> DB2 channels 1, 2, 3
                                      DJ 2 + DJ 3    -> DB2 channel 4 ("guests")
                                                          |
                                               DB2 master out -> PA
                                               DB2 master back over USB -> recording, broadcast
```

- The host plays three decks on channels 1 to 3, as today.
- The host's app receives the other DJs over the network, mixes them, and plays them out of the fourth USB output pair into the mixer's fourth channel.
- The mixer's master (host's decks plus the guests' channel) goes to the PA from the mixer's own outputs. No second sound card.
- The mixer's master comes back over USB (inputs 1/2 on the DB2), so the host's app can record and broadcast the whole mix.
- The host hears the guests like any other channel: cue button, EQ, fader.

**What this changes in what was agreed:**
- **The guests' level has two stops:** each guest's fader in the master controls window (software), then the host mixer's channel 4 fader (hardware). Channel 4 is normally left up, as the user said.
- **The PA volume is the mixer's master knob,** not a software control. In this mode the master controls window can show the master level but not move it, and the software limiter protects the guests' channel, the recording and the broadcast, not the PA itself.
- **The host gives up one deck channel** (three decks, not four).

**Three things the design must solve:**
1. **Timing.** The host's decks reach the PA at once; the guests arrive a few milliseconds later over the network. So each guest's app plays slightly ahead of the clock, by exactly the measured network delay, and every beat lands together. This is possible because decks play recorded tracks. The delay is measured automatically at set-up.
2. **No echo loops.** Guests need to hear the whole mix to bring themselves in. That return must go to their headphones only, never back into what they send to the host. With mixing inside the app this is automatic. With a hardware mixer on a guest's laptop, the return either stays inside the app's headphone cue, or comes in on a mixer channel that is cue-only; the set-up check must test for a loop.
3. **The host is the weak point.** If the host laptop stops, the PA loses everything, because the mixer's sources all come from it. The fallback is a second DJ's mixer cabled to a spare PA input.

**Two PA modes, chosen at set-up:**

| Mode | PA is fed by | Use when |
|---|---|---|
| Through the host's mixer (above) | The host mixer's master output | A DJ hosts and has an external mixer. Least hardware. |
| Straight from the core | A sound card on the core laptop; all mixing and the master level in software | A dedicated core laptop, or a host with no external mixer. The master controls then move the real PA level and limiter. |

**Quick set-up before a gig ("Session set-up").** One page, a few choices, saved as a named rig:
1. Host or join. Laptops on the switch find each other by name; no addresses to type.
2. On the host: PA mode, and in mixer mode which mixer channel carries the guests.
3. On each laptop: what it sends (the app's master, or the mixer's master read back over USB) and where the return mix goes (headphone cue by default).
4. "Check": each laptop plays a short test signal in turn; the app measures each delay, sets the play-ahead, tests for an echo loop, and shows a green tick per DJ.
5. Save as a rig ("Home, DB2 host, 3 DJs"). Next time: load the rig, press Check.

**To verify on the DB2 before this is promised:** that channel 4 can take the fourth USB pair while 1 to 3 run decks and the master still returns on USB inputs 1/2 (believed true from v1's 4-deck External mode and HV-031's recording; not tested in this arrangement).

**Host failure: risk accepted (user decision, 13 Nov, verbatim):** "We need to accept the risk of my laptop stopping or the single laptop dying unless it becomes a extreme risk." So no redundancy is built for the host or core laptop (gap 2 closed as accepted). What stays: guests keep playing locally if the host drops, the app reconnects by itself, and the cable fallback is a note in the set-up page, not a feature. Revisit only if soak tests show the host failing often.

## Deck types and more decks (user idea, 13 Nov; V2-068)

The user: "we need to be able to ... expand the decks options. So right now we've got a single song ... the option for remix decks ... stems decks. There could be other options like a arpeggio sequencer, or a synthesizer, or a drum machine ... we could add decks ... 5 and 6 and 7 and 8, depending on how much real estate there is on the screen. So that's how Harvester could be modularized in the decks format. Obviously, when you DJ, you only really want to DJ with decks 1, 2, 3, and 4".

**The deck is the DJ module's extension point.** A deck slot is a frame; what runs inside it is a deck type. Every deck type follows one contract, and the rest of the app treats them all alike:

| Every deck type must | So that |
|---|---|
| Put out stereo sound to a mixer channel | The mixer, EQ, filter, FX sends, cue and recording work on it unchanged |
| Follow the clock (tempo, beat, bar) and obey play, stop and SYNC | A drum machine, an arpeggio and two tracks stay in time by design |
| List its controls (seam 3) | It draws its own panel inside the deck frame, and controllers map to it without new code |
| Save and restore its state | Layouts, rigs and performance capture (V2-065) work for it |
| Run inside a time budget, and be bypassed if it overruns | A heavy instrument can never stop the music |

**Deck types:**

| Type | Status |
|---|---|
| Track | v1 |
| Stem | v1 (HV-081) |
| Remix, Live Input | Traktor parity (HV-020) |
| Drum machine | New. The v1 Pattern Player, moved out of the FX unit, is the first version. |
| Arpeggio / step sequencer | New. Plays a synth or sampler deck's sound in patterns. |
| Synthesizer | New. An open-source synth engine built in (section 13a of the architecture doc). |
| Sampler | New. Also the home of the drum fill tool's sounds (V2-056). |
| Later ideas | Plugin instrument (VST), audio-to-MIDI bass line, performance capture playback |

Each new type is an extension of the DJ module (rule 5): it can be switched off, and the DJ module works without it. A solo user who never picks one sees only the Traktor-style deck menu with a longer list.

**Decks E to H (5 to 8).** The DJ module allows up to eight deck slots. The default stays four, and A to D are the DJ decks. What extra decks need:

- **Screen.** Extra decks show as compact rows under the main decks (name, pattern or mini waveform, level, play), opening to full size on click or on a second monitor. The layout picks how many fit; nothing changes for a user who stays on four.
- **Mixer channels.** With mixing inside the app, each extra deck gets a small channel strip. With a hardware mixer there are only four channels (three when hosting), so each extra deck is assigned to share one of them (mixed in the app before it reaches the mixer, with its own level), or to the guests' channel.
- **Controllers.** The two X1s cover decks A to D. Extra decks are reached by a layer switch or by focus mapping (the same knobs drive whichever deck is selected), or by another controller.
- **Load.** Every extra deck costs processor time. Each deck type gets a measured budget on the Yoga (HV-086), and the app warns before a layout exceeds it.

**Keeping the idea in its box (rule 1).** A synthesizer is one component in the Engine. It appears in the DJ module as a deck type. If a separate synth or instrument module ever exists (out of scope now), it reuses the same component with a different screen. The idea is filed once, against the DJ module, as deck types.

**Order.** Deck types need seams 2 and 3 (processors with self-drawing controls), so they come after R1. Suggested first new type: the drum machine, because the Pattern Player already exists; then the sampler, the sequencer, the synthesizer. Decks E to H come with the first new type, since a DJ will want all four track decks and an instrument at once.

**Deck types agreed (user, 13 Nov, verbatim):** "yes, I agree with synthesizer, sampler, and sequencer." Those three are agreed as new deck types. The drum machine is still open: the user asked how it differs from the Pattern Player.

**Pattern Player and drum machine deck, compared** (Pattern Player facts from app/src/pattern.rs on rc37-integration, rc.41):

| | Pattern Player (v1, Traktor parity) | Drum machine deck (proposed) |
|---|---|---|
| Where it lives | A mode of an FX unit, next to Single and Group | Its own deck, with its own mixer channel |
| Sounds at once | One sound per FX unit (kick, or snare, or hat...); a full beat needs several FX units, which then can't run effects | The whole kit at once: 8 or more sounds, one row each |
| Pattern | 16 steps, one bar; 8 factory patterns per sound, steps can be toggled | 16 steps per bar, several bars, patterns that can be chained and switched on the beat |
| Per step | On or off | On or off, loudness, and later swing and fills |
| Kits | One built-in kit (808, 8 sounds) | Several kits; later the user's own samples and a track's own drum stem |
| Controls | Volume, Pattern, Pitch, Decay, Ducking, Sample | The same per sound, plus kit, swing, pattern select |
| Through the mixer | Mixed in with the FX unit's deck | EQ, filter, FX sends, cue and fader of its own, like any deck |
| Purpose | A quick extra kick or hat on top of a track, as in Traktor | Building and playing a full drum part live |

They share the same core: sample voices, the step clock and the 808 kit. So the drum machine deck is the Pattern Player's engine with more rows and a deck around it, not a second invention. The Pattern Player stays where it is for Traktor parity; the drum fill tool (V2-056) would use the same engine too.

**Decided (user, 13 Nov, verbatim):** "Pattern player for v1. Drum machine and extra decks for v2." So: v1 keeps the Pattern Player as it is (Traktor parity, an FX unit mode) and gets no new deck types and no decks beyond A to D. V2 adds the drum machine deck (built on the Pattern Player's engine), the synthesizer, sampler and sequencer deck types, and decks E to H. V2-068 covers all of it.

## The SDK: the expansion engine (user, 13 Nov; V2-070; tranche v2)

The user, verbatim: "make a development kit or an SDK ... so that we can create modules over the top the tractor module or harvester module is one ... really architect or engineer the core and the fundamental element as its own piece, and then develop an SDK so that I don't need to have the whole project up. I can just load the SDK and then create modules using the SDK. So that's the expansion engine."

**What the SDK is.** The four seams, written down as stable contracts and shipped as one small package. A module project depends on the SDK only, never on the core's or another module's source.

| In the SDK | What it is | From |
|---|---|---|
| Component contract | A sound-making or sound-changing part: audio in and out, its list of controls, save and restore, the clock, a time budget | Seam 2 |
| Deck type contract | A component that fits a deck slot (V2-068) | Seam 2 |
| Control lists and panels | A component describes its controls and gets a panel drawn for it; a module may also bring its own designed screen | Seam 3 |
| Command list | Every action a module can send to the engine, and the state it can read back | Seam 4 |
| Library access | Read tracks, playlists and analysis from the shared library | Crate interface |
| Dev host | A small program that runs one module by itself: a clock, audio out, a test track, MIDI in, its panel on screen. This is "just load the SDK": no DJ module, no Crate, no full project. | New |
| Test bench | Renders a module offline and checks it: sound in equals sound expected, no clicks, inside its time budget, state restores | Seam 4 (offline render) |
| Template and examples | "New module" starts from a working example: a gain effect, a simple synth deck, a panel | New |

**Three sizes of extension, so ideas stay in their box:**

| Size | Example | What it brings |
|---|---|---|
| Script | "On every 16th bar, open the filter" | A few lines on the command list. No sound code. |
| Component | An effect, a drum machine deck, a synthesizer | Sound and a control list. Appears inside an existing module (as a deck type, an FX slot, a mastering stage). |
| Module | The DJ module, Crate, a synth workstation | Its own screen and a preset of components. |

**How modules get into the app.** Combine Pro stays one program (the one-program rule). Each module is its own project; the app's build pulls in the chosen modules by name and version, and the result is one install with a module list in Settings where each can be switched on or off. Day to day, a module is written and tested in the dev host, without building the app. Loading module files at run time, without a rebuild, is a later option; the contracts are written so that it stays possible.

**An existing standard to lean on: CLAP.** CLAP is an open plugin standard (MIT licence) whose shape is close to the component contract: audio, parameters, state, time stamps. If the component contract is kept compatible with it, open-source CLAP instruments and effects could be built in as components with little glue, for example the Surge XT synthesizer (GPL, fine for a personal build). To check by Dev before it is relied on.

**"Massive X" as a module.** Native Instruments' Massive X is a closed product: its code cannot be built in, copied or reverse engineered. Two honest routes: a synthesizer module of Combine Pro's own, built on an open-source synth engine (the route already agreed for closed products, ARCHITECTURE-platform.md section 13a); or, later, loading the user's own licensed copy in a plugin slot (VST3 host, section 5 step 7). The SDK serves the first; the plugin host serves the second.

**Rules for the SDK:**
1. **The DJ module is built on the SDK and nothing else.** If Harvesta 2 needs a back door into the core, the SDK is not finished. This is the proof that it is enough.
2. **The SDK is extracted, not designed up front.** It takes shape while the DJ module is moved onto the seams (R1), is checked by building a second, different thing on it (the drum machine deck, then a synthesizer), and only then is frozen as SDK 1.0. Designing it first, with no module to test it against, is the over-engineering the user's friend warned about.
3. **Versions.** The SDK has a version; every module says which it was built for; the app refuses a module built for an incompatible one, with a clear message.
4. **A module cannot hurt the music.** Time budgets, bypass on overrun, and no direct access to the sound card or to another module's data.
5. **Separate repositories.** The core and SDK in one; each module in its own. Private, like all of Combine Pro.

**What it changes in the plan.** Nothing in the order of the seams; it adds a discipline and three deliverables (dev host, test bench, template). It is v2: one laptop, one user. In v3 the same contracts are what a module on another laptop speaks over the network.

## Module lifecycle and setups (discussion draft, 13 Nov; V2-071; tranche v2)

The user's question: three years on there are ten modules; someone new, who is not a DJ, wants an Ableton-style module, a synthesizer and a drum machine on a clean laptop. "How would they load up a clean laptop and then select those three elements and then still get the same fundamental performance?" (The user: "This is an example".) Draft answer, not decided.

**The idea that makes it simple: setups.** Nobody picks from ten modules. They pick a setup: a named workstation made of modules, a screen layout and controller mappings. "DJ" is one setup (the DJ module and Crate). "Live performer" is another (clips, synthesizer, drum machine). The DJ module is not special: it is just the first setup. A user can change a setup and save their own.

| Stage | How it works |
|---|---|
| Develop | With the SDK and the dev host, in the module's own repository (V2-070). The test bench must pass before a module can be packaged. |
| Package | One package per module with a label: name, version, the SDK version it needs, what it provides (deck types, components, screens), what it needs from others, its measured processor cost, its licence. |
| Distribute | A catalogue: the list of modules and versions that have been tested together as a set. Private, like all of Combine Pro. |
| Install | One installer. It contains the core and every module in the catalogue; modules that are off load nothing and cost nothing. First run asks one question, "What do you want to do?", and offers setups. Picking one switches on its modules and lays out the screen. |
| Manage | Settings > Modules: each module's on/off switch, version, health and current load. Setups can be saved, switched and copied to another laptop as one file. |
| Update | The core and the modules update together, as a tested set, never one module alone. Only at home, never by itself on a gig laptop; the old set is kept for one-step rollback. |
| Integrate | Modules never talk to each other directly. They meet in the engine: one clock, mixer strips, the command list, the shared library. So a synthesizer, a drum machine and a clip player are in time and in the same mix without knowing about each other, and one controller follows whichever is in focus. |

**Why performance stays the same.** The engine is the same whatever is installed; a module only costs when it is switched on; every module carries a measured budget, so the app can say before a setup is used whether this laptop can run it. After install, a "performance check" plays the chosen setup's stress test on that laptop and reports the result (the same check as today's soak tests, automated).

**On the example itself:**
- "Ableton" as a module: Ableton Live is a closed product and cannot be a module. What can exist is a clip-and-scene module of Combine Pro's own (the clip slots idea in ARCHITECTURE-platform.md section 15). Live itself can only join from outside, by sharing the clock (v3).
- "Someone new": Combine Pro is decided as personal and on the user's laptops only. Designing the lifecycle this way costs nothing and suits the user's own several laptops. Actually handing it to another person reopens that decision (the GPL code built in, the private stem weights).

**Open questions:**
1. One installer with everything inside and setups to choose from (simplest; recommended), or a small core that downloads modules on demand (needs run-time loading and signed packages; only worth it once there are outside module authors)?
2. The first setups to define beyond "DJ".

**Direction set: a small core that downloads modules (user, 13 Nov, verbatim):** "I don't mind that there's a small core that downloads modules on demand, especially if the modules are constantly being updated. We might be downloading them anyway." This answers open question 1 above and replaces "one installer with everything inside". It also replaces "built in at build time first" in the SDK section: modules must load while the app runs.

What it changes:

| Area | Before | Now |
|---|---|---|
| Install | One installer with every module | A small installer: the core, the module manager and the setup picker. Picking a setup downloads its modules. |
| Loading | Modules compiled into the app | Modules are separate package files the core loads at start. Still one program to the user: one icon, one window, no helper tools. |
| Update | Core and modules together, as one tested set | Each module updates by itself, when its author ships. The catalogue still records which versions were tested together, and a module is refused if it needs a newer SDK than the core has. |
| Rollback | The previous set | The previous version of each module is kept; one step back per module. |

What it needs that the build-time route did not:

1. **A fixed boundary between core and module.** The core and a module are built at different times, so the contract between them has to be a stable binary interface, not shared source code. This is the strongest reason to make the component contract CLAP-compatible (CLAP is exactly such an interface for sound and parameters). Dev to confirm.
2. **Screens across that boundary.** A module's panel drawn by the core from its control list (seam 3) needs no screen code in the module, so it crosses the boundary for free. A module with its own designed screen is the hard case; it needs a decision by Dev (a drawing interface, or the module's screen as its own window). This is the main technical cost of the choice.
3. **A gig lock.** Nothing downloads or updates by itself. A laptop can be locked to its current set; updates happen only when the user asks.
4. **Offline laptops.** The gig laptop is offline, so the module manager can export a setup with all its modules as one bundle on a connected machine and install it from a file on the offline one.
5. **A private catalogue and signed packages.** Modules come only from the user's own private catalogue; each package is signed and checked before it loads. Never through the public Harvesta release channel.
6. **A failed module never blocks the start.** A module that won't load or fails its check is switched off with a message; the rest of the setup starts.

## The manager: one small app for installing and updating (user, 13 Nov; V2-072; tranche v2)

The user: Adobe has "this ecosystem download approach", ArtCraft has recently started distributing its applications the same way, and Native Instruments has its own application manager; "a very small tool that sits in the background that monitors and manages all of the different packages. You can select which ones to download, install, and you can also hit and trigger off updates on them automatically or not ... something amalgamating all of those elements, taking the best of breed, making it as light as possible, and having it in the background would be useful."

**What it is.** The module manager from the lifecycle section, as its own small program (working name: the Combine manager). It is the first thing installed on a clean laptop, and it installs everything else: the core, the modules, and its own updates.

**An exception to the one-program rule, on purpose.** The user ruled out "a mix of disjointed tools loading on my laptop". The manager is a second program, so it is recorded as the one agreed exception: it is Combine Pro's own, it is tiny, and it is never needed while playing.

**What it does:**

| Function | Detail |
|---|---|
| Catalogue | Every module and setup available, with a one-line description, size, version and what changed |
| Installed | What is on this laptop: version, health, last used, disk space; update available or not |
| Install, remove, update | Per module, per setup, or everything; one step back to the previous version |
| Automatic updates | A switch per module and one for everything: off, notify only, or update by itself |
| Setups | Pick a setup on a clean laptop; it downloads the core and that setup's modules |
| Offline | Export a setup and its modules as one bundle; install from a bundle on a laptop with no internet |
| Gig lock | Freezes this laptop's set; while locked the manager does not run in the background at all |
| Performance check | Starts the per-laptop check after an install or update (lifecycle section) |

**"As light as possible", made concrete** (the common complaints about the big vendors' managers are weight, background services, and sign-ins):
1. A small native program, not a web browser in a window. Target: a few megabytes on disk, a few megabytes of memory.
2. No always-on service and no start with Windows unless the user turns it on. Background use means a tray icon that checks the catalogue at a chosen interval, and nothing else.
3. Never running during a performance: gig lock, or the core in performance mode, stops it.
4. No account, no sign-in, no activation, no telemetry. It works with no internet, from bundles.
5. It only moves and checks files: download, verify the signature, unpack, switch versions. It never loads module code itself.
6. If the manager is broken or missing, Combine Pro still starts and plays with what is installed.

**Scope guard.** The manager installs and updates. It is not a shop, a library browser, a launcher with news, or a place for settings. Module on/off switches and setups also live inside Combine Pro (Settings > Modules); the manager and that page read the same list.

**Not yet looked at:** how ArtCraft's, Adobe's and Native Instruments' managers actually behave (what to copy, what to avoid). A short comparison is worth doing before this is specified.

## Two levels of connection: plugins locally, the link across the wire (user, 13 Nov; V2-073)

The user: "if I was to load up Harvester version 2 and I would want to introduce into that playing tool a filter or a drum machine as a deck, that could load up as VST in the local application ... use the VST and use some of the other types of standards for that local connectivity. But something that travels from Harvester back to the engine across wire will then need to go back to the CLAP open standard."

**The two levels are right. One correction to the labels:** CLAP, like VST, is a way to load a plugin inside a program on one computer. Neither travels over a network. So:

| Level | What connects | Standard |
|---|---|---|
| Local: a plugin in a slot | An effect in an FX or insert slot, an instrument in a deck slot, on the laptop where the sound is made | **CLAP** is our own format (every module we write is one). **VST3** plugins load through an adapter that makes a VST3 plugin look like a CLAP component to the engine. Other formats could get adapters later. |
| Across the wire (v3) | A laptop's engine and the core's engine | Neither CLAP nor VST. Our own link: the clock, time-stamped commands and state, and the laptop's audio (MODULES-v2.md "Interfaces"). |

A plugin always runs where its sound is made. On another laptop, a VST filter runs in that laptop's engine; what crosses the wire is the finished sound and the control messages, never the plugin.

**What the user asked for, concretely (v2, one laptop):**
- **A VST effect in Harvesta 2:** a filter, a reverb, a mastering plugin, in any FX slot or insert slot (deck, master, recording).
- **A VST instrument as a deck:** a drum machine or a synthesizer in a deck slot. The adapter gives it what every deck type must have (V2-068): its sound goes to that deck's mixer channel; it gets tempo, beat and play/stop from the engine clock; its parameters become the deck's control list, so focus mapping and controllers work; its own screen opens inside the deck or in a window; its state saves with the layout.
- This is how a licensed Massive X, or any plugin the user owns, comes in: as a deck or an effect, used as it is, never copied.

**Rules for outside plugins:**
1. An outside plugin runs in a hidden worker of Combine Pro's own program, so a plugin crash never stops the music (agreed earlier for the plugin host).
2. Each has a time budget and is bypassed if it overruns.
3. A plugin is the user's own installed, licensed copy. Combine Pro only loads it.
4. Our own modules never depend on an outside plugin being present.

**Where it sits in the plan:** it is the plugin host of ARCHITECTURE-platform.md section 5 step 7, now with a defined shape: a VST3-to-component adapter. VST3's SDK is MIT-licensed since October 2025 (research, open-plugin-standards.md), so there is no licence obstacle. It comes after the component contract and deck types exist.

## Crate's wider role: the one audio file manager (user, 13 Nov; V2-074; tranche v2)

The user: the name comes from "digging in the crate of records". Crate "could also handle all the other audio types. For all of the other modules ... a page where it handles audio recordings out of the session, all sessions, any sessions, and it could also handle any audio clips and assets, or any of the other tools that we develop ... I would like to have it as the single file manager that handles all the audio files and all of the recordings. And curating them ... we'd probably need to get an audio file editor".

**Charter change.** Crate was "library and prep for the DJ module". It becomes the single home for every audio file in Combine, for every module. Harvesta stays its biggest customer.

| Shelf in Crate | What is on it | Who uses it |
|---|---|---|
| Tracks | The music library: songs, playlists, tags, cues, grids, analysis (everything already in V2-001 and its items) | Harvesta |
| Recordings | Everything recorded out of Combine: mixes, sessions, per-deck or per-player recordings, performance captures (V2-065) with their track lists | Any module; the Console |
| Sounds | Short audio: samples, loops, one-shots, drum kits, crash sounds, clips cut from tracks or recordings | Sampler, drum machine, drum fill (V2-056), sequencer, later modules |

One search, one tagging system and one preview player across all three shelves.

**How other modules reach it.** Through the Kit's library access: a block asks Crate for "sounds tagged kick" or "the recordings of last night" and gets files back. No module keeps its own private file browser or its own folder of audio. That is the rule that makes Crate the single manager.

**The audio editor (kept small).** A page in Crate, not a second program:
- trim the start and end; fade in and out;
- set the level (normalise to a loudness target);
- split a long recording at markers into separate files; cut a region out as a clip for the Sounds shelf;
- convert and export (WAV, FLAC, MP3) with tags and a track list;
- send a recording through the mastering chain offline (HV-090, seam 4's offline render).

It is not a multitrack editor or a DAW: no arranging, no layering. That would be a module of its own.

**Rules:**
1. **Originals are never changed.** Every edit makes a new file in Combine's own data folder, or is stored as a list of edits and applied on playback or export. The standing rule holds: a song is never deleted, moved or renamed.
2. **Recordings and sounds made by Combine are the user's work.** Nothing is cleaned up automatically; deleting is always the user's own action.
3. **Crate holds audio, not everything.** Presets, mappings, setups and rigs are not audio and stay with their modules and the Package Manager.
4. **Every file knows where it came from:** which session, which tracks, which date, which module made it.

**Open:** what the Recordings and Sounds pages look like; whether clips keep a link back to the track they were cut from (useful for cue points and credits); which open-source audio code to build in for editing and loudness.

**Crate works both ways (user, 13 Nov, verbatim):** "Something that would be good for a sampler would be able to dig into Crate's library of audio including tracks and other samples, and being able to use them in the sampler. So not only will it be the Crate tool be pulling information from all the modules, but it would make its library available to all the modules."

- **In:** every module hands Crate what it makes (recordings, clips, captures).
- **Out:** every module can browse and use everything in Crate: all three shelves, tracks included.
- **One browser for all modules.** Crate provides a browser panel (search, tags, preview) that any module shows in its own screen. The sampler, the drum machine and Harvesta's deck loader all use the same one, so the library looks and works the same everywhere.
- **A track in the sampler.** Pick a region of any track and use it as a sample. The sample is a pointer to the track plus the region and settings, so the original file is untouched and no copy is needed until the user asks for one.
- **The analysis comes with the file.** Tempo, key, beat grid, cues and stems travel with it, so a sampler can slice on the beat, match the clock's tempo and key, or take just a track's drum stem.

**Crate requirement: any library in, any library out (user, 13 Nov, verbatim):** "i want to be able to ingest and export any library: arrive with your rekordbox, Traktor or Serato library, and leave with it." Recorded as V2-075 (chosen). Crate's own model is the hub and each outside format is an adapter with an import side and an export side. Never writes into another app's live database; reports what could not be carried; round-trip tested. Open: Serato keeps cues inside the music files, so exporting them conflicts with the rule against writing tags.

## The Combine Pro track standard: one record per song (user, 13 Nov; V2-077; tranche v2)

The user: "we need to manage our own database. And the database needs to have as many fields as required to take into account the possible requirements of [Serato, rekordbox, Traktor, VirtualDJ, Mixxx, Engine DJ], the Pioneer platform [and] Ableton ... the song records a record in the database, and the database keeps track of all of the cue points and overlays them onto the file as we load them into play. Depending on the module that we load the song into, there'll be additional commands and information that will be loaded for that module, for that song. So the song might have settings for different modules. On export ... an export location where all of the files in the playlist are exported for a particular scenario, i.e. Serato or Pioneer for USB sticks ... We can hit a button and say produce the files as well as any cue points in the format that those applications and DJ software would need ... So we need to create a combine pro standard that carries all of those features."

**The standard in one line.** Every song has one record in Crate. The music file is never changed; everything known or decided about the song lives in its record and is laid over the file when it is loaded.

**What a song's record holds:**

| Part | Contents | Notes |
|---|---|---|
| Identity | Content fingerprint, file path(s), format, length | The record follows the song if the file moves or is renamed (V2-017) |
| Facts | Title, artist and the other tags as read; our analysis: tempo, key, loudness, waveform, stems | Read from the file, never written back |
| Shared performance data | Cues of every kind (hot, memory, load, fade and mix markers), loops, beat grid (one anchor or many markers), each with position to the sample, name, colour and slot | The richest model: a superset of what every app listed above can hold |
| Module sections | One section per module or block that wants to remember something for this song: Harvesta's deck settings, a sampler's slices, a drum machine's pattern for it | A module reads and writes only its own section. Loading a song into a module loads the shared data plus that module's section. |
| Controller cues | The song's layers of saved moves (V2-076) | A section like any other, played by Harvesta |
| Origins | For every imported value: which app it came from, its original units and slot, and that app's MP3 start-offset profile | Lets an export put values back exactly as the app expects |
| History | Play counts, last played, gigs, ratings | Feeds smart playlists |

**Rules of the standard:**
1. **A superset, and open-ended.** A new app or module adds fields or a section; nothing existing changes. Sections a build doesn't understand are kept untouched.
2. **Versioned.** The record format has a version, and every section has its own, with migration when they change.
3. **Written down.** The standard is a document, with a file form (one file per song or per playlist) for backup, for moving between laptops, and as the published format if Combine Pro goes public.
4. **The Kit exposes it.** A module gets a song's shared data and its own section through the Kit's library access (V2-070), never by opening the database itself.
5. **Nothing is lost on the way in.** Import keeps every value an app offers, even ones Combine Pro does not use yet.

**Export packs: one button per destination.** Choose a playlist (or several) and a destination profile; Crate builds a complete export in a chosen location:

| Profile | What is produced |
|---|---|
| Pioneer USB stick | Copies of the songs plus the library and analysis files club players read (the writing side is V2-069) |
| rekordbox (desktop) | Its exchange file with playlists, cues and grids, pointing at the songs |
| Serato | Copies of the songs with Serato's cue and grid tags written into the copies, plus crate files |
| Traktor | A collection file with playlists, cues and grids |
| Engine DJ, VirtualDJ, Mixxx | Their library files, as each is added |
| Combine Pro | The standard's own file form, with everything, for another of the user's laptops |

Each pack: writes only what the destination can hold, in its units and with its MP3 offset profile; never touches the original files (where a format needs data inside the song file, the pack contains copies); never writes into another app's live library; ends with a report of what could not be carried (controller cues and module sections never can); and can be rebuilt at any time, so a pack is disposable.

**This settles the Serato question (V2-075):** cues and grids are written into copies inside the export pack, never into the originals.

## Controller cues, first version: five elements, dead simple (user, 13 Nov; V2-076)

The user, verbatim: "If you we can just focus on Harvester playing a song, and setting a couple of filters over that song, we need to make it very easy for some key effects and some key moves to be recorded onto that song. The usability is the doorway for longevity. So we need to make it really easy for the first let's pick 5 controller queue elements to be saved ... And then as people become used to it, then we can expand it to all types of controller queues."

**Scope of the first version:** one song on one Harvesta deck, five elements, recorded live, played back. Nothing else from the design study (no drawing editor, no versions, no layered sounds, no effect regions) until this is in use.

**The five elements (proposed, to confirm):**

| # | Element | What it lets you save | Example |
|---|---|---|---|
| 1 | Filter | The deck's filter knob over time | A sweep into a breakdown |
| 2 | EQ | Low, mid and high as one element | A dip in the bass for 16 bars |
| 3 | Volume | The deck's level over time | A slow build-in on a quiet intro |
| 4 | Stems | The level or mute of drums, bass, other, vocals | Vocals out for a verse |
| 5 | One effect | The amount of one chosen effect (echo by default) | An echo tail on the last beat of a phrase |

**How it works for the DJ (the whole interface):**
1. **One button per deck: record.** Press it, play, move any of the five controls. Each move is written at that point in the song. Press again to stop. That is all there is to making one.
2. **It plays back by itself.** Load the song and the moves are there. A lit badge on the deck says so.
3. **One button: raw.** Press to hear the song without the moves; press again to bring them back.
4. **Your hand wins.** Touch a control that has a recorded move and your hand takes over until that move ends.
5. **Undo and clear.** Undo the last take; clear one element; clear everything for this song.
6. **You can see it.** A thin coloured line per element on the waveform, with its own on/off setting.

Recording can start and stop on the beat, so a move lands cleanly without careful timing.

**What is left out on purpose until people use this:** drawing and editing moves by mouse, named versions, copying between songs, effects over a region, layered sounds, loop treatments, jumps.

**To check before it is promised:**
- On the user's rig the mixing is on the Xone:DB2, whose knobs are analogue and cannot be recorded. Elements 1 to 3 would be Harvesta's own filter, EQ and level, applied before the sound reaches the DB2 and moved from an X1 or the screen. Whether Harvesta 1's external-mixer mode can apply them needs a check in the code.
- Which X1 controls are free to map to the five elements.

**Controller cues: the user's decisions (13 Nov).** The feature has no name yet ("I'll have to think about that over time"); "Trellis" is not adopted. The user's own word for it in use is "overlay": a song has a clean version and a controller overlay version.

| Point | Decision (user's words) |
|---|---|
| Clean and overlay | "part of the user interface for this particular function would be clean version and then a controller overlay version". One control switches between the song as it is and the song with its overlay. |
| On load | Starts on. "the button ... to identify that there is an overlay is flashing gently, not bright blinking red lights, but just a gentle cue that there is an overlay." |
| Hand on a knob with a recorded move | The value goes straight to the hand's position: "a quick jump to where my hand position is, and just leave it at that because that should be a learned experience for DJing. We don't want to take too many things away and automate for the DJ too far." No automatic smoothing. |
| Hand off | "when I release my hand, it goes back to the ... controller cue point back to the program." |
| Name | Open. |

**One gap in "release" (to settle):** ordinary knobs, including the X1's, cannot tell when a hand lets go. Proposed rule: the overlay takes the control back once the knob has not moved for one bar, on the next bar line; a "back to overlay" button does it at once. Whether it returns by a jump or a one-beat glide, and the length of the wait, are settings. Buttons (stem mute, effect on) have no such problem.

**Where Combine Pro is heading (user, 13 Nov, verbatim):** "it will be creeping towards a full music production tool, and the aim of Combine Pro would be to bridge the gap between DJ queuing random samples to something between DJing music production and mastering in a live state. So you've got something like Ableton drum sequences, synthesizers being really accessible now, arpeggiators, and mixed directly into the DJ software. So you've got DJing being closer to production." So moving towards production is the intended direction, not a risk to hold back. What stays a discipline is order and simplicity: each step has to be easy first (the five elements), then widened.

**Export packs confirmed (user, 13 Nov).** The user's example: about 700 songs in the library on the Yoga and the Carbon; a playlist of 25 to push to Serato. "those 25 songs need to packaged up so they work in Serato with all of the cue points. And they would be copied external to the library to an export folder ... I wouldn't use my original files. I will press export, and then that will then be pushed out to an external location for me to then grab and then move out. Same for Pioneer USB and Record Box and whatever else. Cues are written to copies, correct. Never into originals. The originals stay as they are, and they're embedded into the library." So every export pack, for every destination, contains copies of the songs plus the cue data in that destination's format, in a folder outside the library that the user then moves. Crate never writes into the other app's own library; the user takes the pack there.

**Name agreed for controller cues: Trellis** (user, 13 Nov): "Trellis is a good name for the controller [cues]. But I'm going to still call them controller [cues] because that's what I've got in my head now." Both words are used; see NAMES-v2.md.

**Controller cues and the DB2 (user, 13 Nov):** "the DB2 EQs, the lows, mids, highs, and the volume are on the mixer and they're not recorded or sent back as MIDI ... that should not stop us from developing this when I then start to play with actual EQ design for that particular song." So the DB2 limit is accepted and does not hold the feature back. Consequences for the first version:
- EQ, filter and volume moves are designed with Harvesta's own controls (on screen, or mapped to an X1 or another MIDI controller), not with the DB2's knobs. This suits "EQ design for a song" as a preparation job as well as a live one.
- On playback the saved moves are applied inside Harvesta, before the sound reaches the DB2 channel. The DB2's own EQ and fader then work on top, by hand, as always.
- Stems and the effect are unaffected: they are Harvesta controls already.
- Still to check, once: whether Harvesta's external-mixer mode can apply its own EQ, filter and level to a deck, and whether any DB2 control sends MIDI at all (the A&H manual; not checked here).

**Controller cues: the first elements follow the hardware (user, 13 Nov).** "Harvest's ability to take input from the X1 and the DB2 ... will shape what [effects] and the 5 elements ... we might change the priority of which elements that we can introduce first ... because I can't directly influence EQ and volume right now." So the first five are the ones the user's hands can reach today. Each X1 MK1 drives an effects unit: an on button, a dry/wet knob and three more knobs and buttons.

Revised first five (proposed, replacing the earlier list):

| # | Element | Controlled from | Note |
|---|---|---|---|
| 1 | Filter | An X1 effect knob, with the filter loaded as the unit's effect | Gives "a couple of filters over that song" without the DB2 |
| 2 | Effect amount | The X1's dry/wet knob | Echo, reverb or any effect in the unit |
| 3 | Effect on and off | The X1's effect buttons | Lands on the beat |
| 4 | Effect settings | The X1's other effect knobs | For example echo time or feedback |
| 5 | Stem mutes | X1 buttons on a shift layer, or the screen | Vocals out for a verse |

Second wave, when Harvesta has its own controls for them or another controller is mapped: EQ (low, mid, high), volume, stem levels. Which X1 controls are free for stems, and the exact mapping, is for the controller set-up (HV-048, V2-054).

**Controller cues: letting go, decided (user, 13 Nov).** "Automatic. Once the knob ... has not moved for 1 bar, then the overlay takes back control. On the next bar line. That sounds good to me." So: after a hand takes over a control, the overlay takes it back once the knob has been still for one bar, on the next bar line. A "back to overlay" button for doing it at once stays as proposed, and the length of the wait and whether the return jumps or glides stay as settings.

**Controller cues: first five confirmed (user, 13 Nov).** "Yes, those five are good for the first version." Filter, effect amount, effect on and off, effect settings, stem mutes.

## Answers from the user, 13 Nov (late)

- **Licence enquiry emails** (zplane, iZotope, AudioShake): "I've already sent them off." Nothing to draft; replies are awaited.
- **Recorded loops and Trellis:** "Recorded loops are also saved with an overlay. So they can be edited again, just in case the loop wasn't effectively done right." A recorded loop is stored clean, with its moves as an overlay, never with the effects baked in.
- **Named Trellis versions per song:** not decided ("we'll have to think about that"). The first version has one overlay per song.
- **Setups pin exact module versions:** yes ("it should"). How it works is described below.
- **Two headphone cues on one laptop (stage 10):** not worked out. The user's thoughts: it may resolve itself in the mixers ("if you have two DJs, you will have two analog decks"), each mixer having its own headphone cue; or both DJs share one cue ("two headphones on the one point, so they both listen to the same thing"). Kept open. Note: two mixers still means two sound devices on one laptop, which is the thing stage 10's stream-input block exists to solve.
- **Trademarks:** not of interest; no checks to be done.
- **The Word summary:** a point-in-time file; not to be kept up to date or reproduced.

### How pinning and signing would work (proposal, in plain words)

**Pinning.** A setup is a small file listing its modules and blocks. Each line can name an exact version ("Harvesta 2.3.1") instead of "latest". A pinned setup always loads exactly those versions, whatever newer ones are installed, so a gig set behaves the same next month as it did tonight. Combine Package Manager keeps every version that any setup pins and will not remove it. "Lock this setup" pins everything in it at its current versions in one step; "unlock" lets it follow updates again. The gig lock is the same idea applied to the whole laptop.

**Signing.** The purpose: Combine Pro should only ever load module files that really came from the user's own catalogue, unchanged.
1. One key pair is made once. The secret half stays with the user; the public half is built into Combine Pro and the Package Manager.
2. When a module is published to the catalogue, it is stamped with the secret key (a signature).
3. Before loading or installing a module, the Package Manager and Combine Pro check the stamp with the public half. A file that was altered, damaged in download, or made by anyone else fails the check and is refused.

What the user has to do: keep the secret key somewhere safe (a password manager, plus one offline copy, for example on a USB stick in a drawer), and nothing else. If the key is lost, new modules cannot be stamped: a new key pair is made and one Combine Pro update carries the new public half. If the key is stolen, the same fix applies, and nothing already installed is harmed. For a private project on the user's own laptops this is a light safeguard, not a ceremony; it matters more once anything goes public.

### Pinning, going back, and unsigned tools: the user's decisions (13 Nov)

The user: pinning is "an excellent idea ... especially for somebody that is looking to run a gig on a particular setup. They don't want new features popping up in the middle of ... their gigs. Or incompatibility issues before they go out to play."

| Point | Decision (user's words) | How it works |
|---|---|---|
| Go back after an upgrade | "they also need to be able to go back to that setup if they found out that their upgrade didn't work effectively. Or they didn't like it." | Before any update, the Package Manager saves a snapshot: the exact versions of the engine and every module and block in the setup. "Go back" restores a snapshot in one step. Snapshots are kept until the user removes them, and a locked gig setup is itself a snapshot. |
| Update the engine and the tools separately | "give the option of updating the engine and leaving the user interface tools. And vice versa." | Combine Engine and each module are separate packages with their own versions. Each module states which Kit versions it works with; the engine states which it provides. The Package Manager offers any update on its own and refuses a combination that does not match, saying why. |
| Signing | "I think signing should be there." | As described above: packages built through the in-house pipeline are stamped and checked. |
| Bring your own, unsigned | "I also want to give the option of bringing your own tools in case they're not signed ... signed applications that have been developed in-house are branded as such, and any tools that are built outside that weren't built through this pipeline don't have the badge of honor ... use it at your own peril." | Signed packages carry a badge (a "verified" mark) in the Package Manager and in Settings > Modules. Unsigned ones can be installed and loaded, shown plainly as unverified, without the badge. Proposed safeguards: a setting "allow unverified modules", off by default; an unverified block runs in a hidden worker with a time budget, as outside plugins do, so it cannot stop the music; a setup that contains one shows it. |

**Does the key have to be secret? (the user: "I'm not sure if it needs to be secret unless it absolutely needs it.")** Only one half does, and it must. The key has two halves. The checking half is public and is built into every copy of Combine Pro. The stamping half is the secret: whoever holds it can award the badge. If it were not secret, anyone could stamp anything, and the badge would mean nothing. The only alternative without a secret is a plain checksum, which catches a damaged download but not a forged or altered package. The cost of the secret is small: one small file kept in a password manager with one offline copy, used only when publishing.

**The badge, settled (user, 13 Nov).** "Let's keep the stamping half secret so that only in-house products can be marked as with badge. But the limitation stops there. It's superficial badge, but it's a very much a protected badge ... anyone else doesn't get the badge ... anybody can produce a product, a module, or a block, or a filter, or whatever they want in any fashion that can engage completely at 100% with the core. So there's no limitation of functionality."

- The stamping half of the key is secret. Only packages built through the in-house pipeline get the verified badge.
- The badge is a mark of origin and nothing else. An unverified module or block has the same access to Combine Engine, the same Kit contract and the same abilities as a verified one.
- This replaces the safeguards proposed above for unverified packages: there is no "allow unverified modules" switch and no separate worker for them. They are shown as unverified, and that is the only difference.
- The rules that apply to every block still apply to all alike, badge or not: a time budget with bypass on overrun, version and compatibility checks, pinning, snapshots and the gig lock.
- Signature checking still protects verified packages: a verified package that has been altered loses its badge and is shown as unverified, never silently loaded as verified.

**Trellis and shared effects units: decided (user, 13 Nov).** The user: "Who owns the overlay in a fight between Deck A and Deck B? ... it will probably be the one that's playing. So it'll be Deck A that wins that fight ... Is there a way to introduce both of those songs independently with their own special filters? And this could mean the deck pulls the filter down as a module into the deck itself. So now you've got deck attributed filters rather than global filters that are attributed to the deck."

- **Deck effects.** Each deck gets its own effect slots, inside the deck. A song's overlay plays its filter and effect moves there. Two songs with overlays on two decks each have their own, so they never fight, and the shared effects units stay free for the DJ's hands.
- **Recording is unchanged for the DJ.** Arm the deck, move the X1's effect knob as usual; the move is written for that deck's song and plays back in the deck's own slot.
- **The fallback policy,** wherever two decks would still compete for one thing: the deck that is already playing wins; the other does not get the effect.
- This is the block idea applied to a deck: an effect is a block plugged into a deck's slot (ROADMAP.md stage 5 makes that general; stage 3 needs it for the filter and the chosen effect only).

**Platforms that lock themselves (user, 13 Nov).** "Serato and Pioneer being licensed and only accepting hardware is an issue and may limit some of the things we develop and im ok with that ... I dont think we need to create plugins for them if it continues along that issue. we should try for those systems that allow it and leave the ones that dont." So, for the parked bridge (V3-007): no workaround is built for an app that refuses outside sound cards or plugins. The bridge is attempted only for apps that allow it (Ableton Live is the clear case). This does not affect Crate's import and export packs, which use files, not a live connection.

**The deck's own effect slot: how it is used and edited** (the user prefers the hidden deck slot, and asked how it would be used or edited).

The slot is "hidden" only in the sense that there is nothing extra to manage. What the DJ sees and does:

| To do this | You do this |
|---|---|
| See what a song's overlay holds | A small overlay strip on the deck shows the effect in the slot (for example "Filter") and its value right now; thin coloured lines on the waveform show where the moves are |
| Choose the effect for the slot | Pick it in the overlay strip before recording. First version: the filter, plus one effect of your choice |
| Record a move | Press the deck's record button, play, turn the X1's effect knob. Press record again to stop |
| Change a move you don't like | Record over that part again: the new take replaces the old one for that stretch only |
| Undo | Undo the last take |
| Remove | Clear one element (say, the filter moves) or the whole overlay |
| Hear without it | The clean/overlay switch |

Later, not in the first version: dragging the lines on the waveform with the mouse, and copying an overlay from one song to another. Editing in the first version is by re-recording, because that needs no new screen and uses the hands the DJ already has on the controller.

**Trellis on the deck: a view you switch into (user, 13 Nov).** "deck A would have regular audio file playing, and there'd be a button on the deck that would then change the visual [of] the deck to incorporate the effects, the Trellis effects. So the user interface would change on that button press, and I can then manipulate those effects. Recording, editing, undoing, removing ... And then once I was happy with it, I can then toggle off that overlay or that visual ... and go back to the original deck where that would play. Normally."

- **Normal deck view.** The deck looks as it always has. The only Trellis things on it are the small indicator (gently flashing when the song has an overlay) and the Trellis button.
- **Trellis view.** Pressing the Trellis button changes that deck's panel: the overlay strip with the slot's effect and its value, the effect picker, record, undo, clear, and the moves drawn on the waveform. The X1's effect knobs act on this deck's own slot while the view is open. The song keeps playing throughout.
- **Back.** Pressing the button again returns the deck to its normal view.
- **Two separate switches (reading to confirm with the user):** the Trellis button shows or hides the tools; the clean/overlay switch decides whether the overlay is heard. Leaving the Trellis view does not turn the overlay off: back in the normal view the song plays with its overlay, as decided earlier, unless clean is chosen.
- One deck at a time can be in Trellis view in the first version, so the X1's knobs are never ambiguous.

**Trellis view and the overlay: confirmed (user, 13 Nov).** Asked whether showing the tools and hearing the overlay are two separate switches, so that the song keeps playing with its overlay after the Trellis view is closed: "yes." The Trellis button shows or hides the tools; the clean/overlay switch alone decides what is heard.

## Scripting (user, 13 Nov; V2-087)

The user: "One feature that we have incorporated that I think [Mixxx] does is the ability to write scripts, add scripts, and encode things via a scripting element or a module or a platform. How does [Mixxx] do that, and how can we incorporate it into this?"

**How Mixxx does it** (from the validated Mixxx study, reference/research/v2/mixxx.md, findings F15 to F22):
- Scripting exists for **controller mappings**. A mapping is an XML file that lists JavaScript files; each physical control is bound to a script function, which receives the MIDI values.
- Scripts reach everything through one **control bus**: hundreds of named controls such as `[Channel1] play` or `[Master] crossfader`, with a published list. They read and set values, react to changes ("connections"), run timers (about 20 ms resolution), set soft takeover, and send MIDI back to light LEDs.
- A **Components library** gives ready-made Button, Pot, Encoder, Deck and Effect Unit pieces, with shift and layer switching, so a mapping is mostly declarations.
- Since 2.5, a mapping can **declare its own settings** (on/off, number, list), and Mixxx draws a settings page for them.
- Mappings are shared in two tiers: certified (bundled) and community (forum files).
- Limits: scripts only run inside controller mappings, not as general automation; timing is only as good as a timer; nothing runs at a point in a song (VirtualDJ does that with "action" cue points that run a script when playback reaches them).

**How Combine Pro does it: scripts on the command list.** The accepted backbone already gives us what Mixxx's control bus gives it (one state, changed only by commands), so scripting is a thin layer on top, not a new system.

| Part | What it is | Better than Mixxx because |
|---|---|---|
| The language | One embedded scripting language inside Combine Pro (no separate program). Recommended: JavaScript, as Mixxx uses, run by a small engine built into our Rust code (QuickJS through `rquickjs`, MIT; to confirm). Alternatives: Lua (`mlua`) or Rhai (pure Rust). | Familiar to most people; and Mixxx's 200-plus controller mappings become readable references, with a compatibility layer possible (private builds; Mixxx is GPL) |
| What a script can touch | The command list and the state, under the same names the screen and controllers use, published as a list (like Mixxx's control list) | Nothing a script does is possible only by script, and nothing the screen does is closed to scripts |
| Timing | Scripts never run on the audio thread. They send commands stamped with clock time: "at the next bar", "in 4 beats" | Exact on the beat, not "within one 20 ms timer tick" |
| Where scripts live (4 places) | (1) **Controller mappings**, with a Components-style library and layers; (2) **event scripts**: on beat, bar, phrase, track load, cue reached, deck start; (3) **action cues in a song**: a script runs when playback reaches a point, stored in the song's record beside its Trellis (VirtualDJ's best idea); (4) **user buttons**: a button or pad that runs a script (macros) | Mixxx has only (1) |
| Settings | A script declares its settings; Combine Pro draws the page | Same as Mixxx 2.5, for every kind of script, not only mappings |
| Safety | A script can only send commands and read state. It has a time budget; an error stops that script with a message, never the music. No file or network access. | Matches "a block can never stop the music" |
| Working on scripts | A script console; reload on save; a log; tests that replay recorded controller input (V2-052) | Faster to write and check |
| Sharing | A script is a small package. In-house ones carry the verified badge; anyone else's work fully, without it (the badge rule) | Same model as modules and blocks |

**What it gives the user, in examples:** an X1 layer that does exactly what you want; "every 16 bars, open the filter for one bar"; "when this song reaches the drop, switch the drum stem back on"; a pad that does a four-step routine with one press; a mapping for a friend's controller, written in an evening.

**How it relates to Trellis.** Trellis records moves by hand; a script describes them in rules. An action cue is one discrete step that lives in a song like a Trellis lane. Both are commands on the same timeline, so they never conflict in kind; where both set the same control at the same moment, the hand wins, then Trellis, then a script.

**Order.** The command list (roadmap stage 1) is the precondition. The script runtime and event scripts come with the Kit (stage 5). Controller mapping scripts come with the controller set-up rework (V2-054). Action cues come with Trellis's second wave (stage 6).

## One look across the suite (user, 13 Nov)

The user: "make sure that anything with Harvester as the base really does align precisely to the look and feel and the visual cues that Harvester has ... continue the visual cues, the visual design, the user experience, the size of the buttons, the size of the text, as precisely as we can across all of the different tools within this suite of products."

Rule: every Combine Pro screen is drawn with Harvesta 1's own design tokens, taken from its code (rc37-integration: widgets.rs, ui_deck.rs, ui_main.rs, ui_browser.rs) and kept in reference/design/fc.py: one face (Segoe UI Semibold), the same greys (deck #181818, rows #1f1f1f, blocks #262626, borders #363636, waveform #121212), text #c8c8c8 and dim #787878, deck blue #448bf6 for lit buttons, list selection #253b5b, orange deck letters #e86e28, square panels and 2 px button corners, 31 px buttons, the deck's text sizes (titles 17, times and BPM 20, labels 15, small caps 9 to 11). Trellis uses Harvesta's insert orange #f08c14. New features extend Harvesta's own patterns rather than adding new ones: Trellis is a fourth advanced-panel tab (MOVE, CUE, GRID, TRELLIS) and a TRELLIS button in the deck stripe beside SYNC and MASTER.

**Visual design paused (user, 13 Nov, verbatim):** "I need to put the visual design aside for now and decide closer to build time." The sketches in reference/design stay as they are (built on Harvesta 1's tokens). Open for build time: whether to base Harvesta screens on real Harvesta screenshots, a pixel-matching pass for the new screens (Harvesta's real icons as vectors), and a final design review.

## Products that run on their own (user, 15 Nov, via V3.0 planning)

The user, verbatim: "the crate and something like the synthesizer and possibly other modules and applications could be developed that will and could run on their own. The clear case of a synthesizer being able to run on its own with its own VSTs and plugins that will plug into it, and it will generate its own ... MIDI code ... and be able to input and output music as a standalone application is viable and will be a thing." And on Crate: "I would have one laptop where I have all of my music, or maybe my mini PC ... on that PC, I only have Crate installed, and Crate would help me build my library, set my playlists, organize my music and my audio files, trim them, edit them, add cue points, similar to what you can do with Rekordbox. And then once I'm ready to play them, I can then share those packages with Crate on my Yoga."

What this sets for v2:
- **Each module can ship as its own program** on the Combine Engine: Harvesta (already), **Crate alone** (library, prep, editing, cues, export packs; no Harvesta needed on that machine), and later a **synthesizer** that hosts plugins and sends and receives MIDI and audio. The synthesizer is therefore both a deck type inside Harvesta (V2-068) and, later, a module of its own (new candidate V2-096).
- **Crate to Crate by folder or stick (v2):** an export pack in the Combine Pro form carries songs, their records, cues, grids and Trellis overlays to Crate on another machine, which imports it. The network and two-way sync between machines are v3 (V3-010, owned by V3.0 planning).
- Open, not decided (put to the user by V3.0 planning): the repository strategy, including whether Combine Pro takes a copy of Harvesta's code or Harvesta itself is restructured onto the platform.
