# Harvesta as a platform: code review, and how to extend it

> **Order of work (13 Nov 2026):** the single roadmap is [ROADMAP.md](ROADMAP.md). Any other order of work in this file (steps, releases R1 to R4, slices) is history.

> **Names and current picture (13 Nov 2026):** the agreed names are in [NAMES-v2.md](NAMES-v2.md) (family: Combine Pro; parts: Combine Engine, Harvesta, Crate, Combine Kit, Combine Package Manager, Combine Console, Combine Link; design words: module, block, deck, setup, rig). Older wording below is kept where it quotes the user or records history; NAMES-v2.md note 3 maps it.

Reqs, 13 Nov 2026. Reviewed: branch `rc37-integration` at `1ea85c2` (the rc.40 work). This is a proposal for the user to decide on; nothing here is built.

## 1. The verdict in five lines

- The sound engine's core is good, and better than "vibe-coded": the audio thread owns the engine and never locks, allocates or touches files. The screen talks to it through a lock-free command queue.
- But it is one program, not an engine with an app on top. Everything is one flat crate of 77 files and 81,700 lines, and the engine code reaches into screen code in about 8 places.
- The signal path is fixed: decks, a fixed mixer, a fixed master chain. Effects are one closed list inside one big processor. Every new sound feature means editing the core.
- So your friend is right about the direction, and wrong only about how far away it is. The blocks exist; they are welded together.
- The fix is not a rewrite. It is four seams, added one at a time, with the screen looking the same after each step.

## 2. What the code looks like today

| Area | What I found | Good or a problem |
|---|---|---|
| Real-time link (`rt.rs`, `audio.rs`) | The audio thread owns `RtEngine`. The screen edits a copy (the "mirror"); once per frame the differences go over as commands, and status comes back. A supervisor reopens a failed sound card. | Good. This is the hard part of an engine, and it works: 0 gaps in the 30-minute Yoga soak. |
| Tests | 664 tests, plus picture comparisons of the screen against Traktor. | Good. They let us move code safely. |
| Dependencies | Few and clean: cpal, symphonia, rustfft, Signalsmith Stretch (MIT), ONNX Runtime for stems (private). No Mixxx or other GPL code. | Good. The licence choice is still open. |
| Structure | One crate, no folders, no library boundary. `egui` (the screen toolkit) is used in 16 files that are not screen files, such as `library.rs`, `stemdeck.rs`, `nistem.rs`, `wave.rs`. | Problem. Nothing stops engine code depending on the screen. |
| Engine reaching into the screen | `outputs.rs` calls `ui_master`; `pattern.rs` uses the X1 code; `track.rs` uses the app's settings; `wave.rs` uses deck-screen constants. | Problem. These are the welds to cut first. |
| Signal path (`engine.rs`) | One `Engine` with fixed decks, mixer and master chain. No way to insert a new processor on a deck, the master or the recording. | Problem. This blocks the mastering suite and plugins. |
| Effects (`fx.rs`, 3,584 lines) | One closed list (`FxKind`) and one processor that switches on it. Pattern Player lives inside the FX unit. | Problem. A new effect or instrument means editing this file. |
| The mirror | Every new engine setting needs hand-written "compare and send" code in `rt.rs` (1,596 lines). | Friction on every feature. |
| Commands | The X1, keyboard and MIDI already act through one `Act` list and one `apply()`; Traktor's command table is in. | Good seam, half built. The screen bypasses it. |
| Offline rendering | Only inside tests. There is no "render this faster than real time to a file". | Missing. Mastering recordings and Crate need it. |
| Decompiled code (`orig_dsp.rs`, 410 lines) | The Classic EQ, the Classic limiter and one filter were rebuilt from decompiled Traktor code. | Legal risk for any public build. Replace with our own, fitted by measurement. |

## 3. Your requests today, checked against the code

| What you asked for | Fits today's code? | What it needs |
|---|---|---|
| SYNC on the master deck hands over to the clock | Yes. Done in rc.38. | Nothing. |
| Effects re-matched, NI stem files, per-stem FX send | Yes. These are changes inside existing blocks. | Nothing new. |
| Pattern Player | It works, but it had to be built inside the FX unit. | Seam 2 below, so instruments are their own modules. |
| A proper Maximizer | Possible now, as one more limiter type. | Better as the first module on seam 2. |
| A full mastering suite in a pop-up (Ozone-class) | No. There is nowhere to insert it and no way to show its controls without hand-building a screen. | Seams 2 and 3. |
| The real Ozone (your own licence) | No. There is no plugin host. | Seam 2, then a plugin host. Never by copying or scanning Ozone. |
| Mastering "on any rig" | Partly. See section 6. | Insert points on every bus, plus offline rendering. |
| Your friend's bass-line idea (loop, isolate bass, to MIDI, play variations) | The pieces exist apart: loops, stems, a step sequencer. They can't be chained. | Seams 2 and 4. |
| "Without taking away from the user interface" | Yes, if new features arrive as panels and pop-ups. | Seam 3. The Traktor-style screen stays as it is. |

## 4. The architecture: four seams

Today everything is in one box. The proposal is five layers, where each layer may only use the ones below it. The compiler enforces that, so the welds can't grow back.

```
  App        the Traktor-style screen, Preferences, pop-up panels        (egui)
  Control    one command list: screen, X1, MIDI, keyboard, test scripts, extensions
  Modules    effects, mastering, instruments, plugin host, analysis jobs
  Engine     clock, decks, buses with insert slots, real-time link, offline render
  IO         sound cards (ASIO), MIDI and HID devices, files
```

**Seam 1: a real engine library.** Move the engine, effects, stretch, stems and analysis into their own crate with no screen code and no Windows code. Cut the 8 welds. Nothing changes for you; the 664 tests and the screen pictures prove it.

**Seam 2: processors and insert slots.** One small contract: "a processor takes audio in, gives audio out, and lists its controls". Every deck, the master, the recording and the headphone bus get slots that hold processors. The limiter and Maximizer move onto it first. Then:
- the mastering suite is a set of processors (EQ and tonal balance, multiband dynamics, imager, saturation, maximizer);
- a plugin host is one more processor, which runs a VST3 plugin in a separate process, so a plugin crash never stops the sound;
- Pattern Player and future instruments are processors too.

**Seam 3: controls that draw themselves.** Because a processor lists its controls (name, range, unit), Harvesta can draw a pop-up panel for it and keep the screen and the audio thread in step without hand-written code. That removes the mirror friction, and it is how new features arrive "without taking away from the user interface": the main screen stays; each module brings its own panel. A module that deserves a designed screen (like the mastering suite) can still have one.

**Seam 4: one command list, and offline rendering.**
- Everything the screen does goes through the same command list the X1 and MIDI use. Dev is already building the first new client: the test script (`--script`). Extensions and automation come free.
- The same engine can render faster than real time to a file. That gives mastering of recordings, Crate's batch jobs, and tests that listen to real output.

## 5. The approach: one bite at a time

No rewrite and no long branch. Each step ships in a normal build, and the screen looks the same after each one.

| Step | What | Size (rough) | You get |
|---|---|---|---|
| 0 | Finish and freeze the gig build (v0.5). Play the 3-hour mix. | in progress | A stable Traktor-parity app. |
| 1 | Seam 1: split into engine and app crates, cut the welds. Replace the decompiled code. | 1–2 weeks | Nothing visible. A clean, publishable core. |
| 2 | Seam 4a: all screen actions through the command list. | about 1 week | Scriptable tests; fewer hands-on checks. |
| 3 | Seam 2: processors and insert slots; limiter and Maximizer moved onto them. | 1–2 weeks | The proper Maximizer. |
| 4 | Seam 3: self-drawing panels. | about 1 week | Pop-up panels for any module. |
| 5 | Mastering suite v1 as processors, with a light live mode and a full offline mode. | 3–4 weeks | Tune, colour and master in a pop-up. |
| 6 | Seam 4b: offline rendering. | about 1 week | Master a recording or a track to a file. |
| 7 | Plugin host (VST3, separate process). | 2–3 weeks | The real Ozone Elements, with your licence. |
| 8 | Audio to MIDI for a single line (bass), plus a sampler on the sequencer. | 2–3 weeks | Your friend's bass-line demo. |
| later | Remix decks, more instruments. The extension API is now the SDK (V2-070, MODULES-v2.md), extracted during steps 1 to 4. | | |

Rules for every step:
- The gig path (decks, sync, DB2, X1) is never changed in the same build as a seam.
- Each step has a speed check on the Yoga: 4 decks, 0 gaps, never under 30 fps.
- A module that fails or runs out of time is bypassed; the music keeps playing.

## 6. Where mastering is possible, on any rig

Mastering can only touch sound that passes through Harvesta.

| Rig | What Harvesta can master | What it can't |
|---|---|---|
| **Internal mixing** (laptop sound, or a controller with a sound card, like the Mixtrack) | The master output: everything the room hears. Also the recording and the headphone cue. | Nothing: this is the full case. |
| **External mixer with a channel per deck** (your DB2) | Each deck before the mixer (tone, colour, a limiter per deck). The recording, because the DB2 returns its master on USB inputs 1/2. | The room sound itself: the mix happens inside the DB2, after Harvesta. |
| **External mixer, sending the master back out** | The DB2's master comes in over USB, is mastered, and goes out of a spare output pair to the PA. | Possible, but the room then hears the mix one round trip late (about 20–30 ms) and your mixer headphones no longer match the room. Not recommended live. |
| **Analogue mixer with a simple sound card** | Each deck before the mixer. The recording, if the mixer's record out is wired to a sound card input. | The room sound. |
| **Offline** (any rig) | Any recording or track file, with the full suite and no speed limit. | Nothing. |

So for your DB2 rig, a mastering suite is most useful in three places: per-deck colour, the recording, and offline. With Internal mixing it masters the whole output live.

## 7. Decisions for you

**Decided, 13 Nov 2026 (the user):** "V1.0 is still be parity ( as close as we can be) with V2.0 being next generation including the four seams." So v1 stays the Traktor-parity track, and the four seams, the mastering suite and the plugin host are V2.0. Section 5's steps 1 to 8 are the V2.0 plan; step 0 is v1. Also decided the same day: "yes, own repository". V2.0 (Combine Pro) gets its own repository, started as a copy of v1's code once v1.0 parity is done, so question 3 below is answered. Questions 2 and 4 are still open.

1. **Go ahead with this direction?** That means: after v0.5, new features go through the seams, and Traktor-parity extras (Remix decks and so on) wait for seam 2.
2. **Open or closed?** If others are to build on it, the core's licence must be chosen before step 1. The core has no GPL code today, so both are possible. Using Mixxx code later would force GPL.
3. **Name and scope.** Is this "Combine Pro V2.0", with Harvesta v1 frozen as the gig app? Or does Harvesta itself grow into it, step by step, as above? I recommend the second: one codebase, no second app to keep alive.
4. **The decompiled code.** OK to replace `orig_dsp.rs` (Classic EQ, Classic limiter, one filter) with our own, fitted by measurement, before anything is published?

## 9. The engine as a service (added 13 Nov, from the user's chat with their friend)

The friend's idea: the engine is "wholly its own thing", with an API that apps hook into, streams coming out of it, sends and receives, several apps playing into the same engine (for example lighting and visuals), and node workflows. The user's worry: every new dial on screen needs a physical dial, and they don't want a huge button board.

How it fits the four seams:

| Idea | Where it lands | Note |
|---|---|---|
| A core "time-keep and audio mixing engine" that other things latch onto | Seam 1 (the engine library), then wrapped as its own process | The app becomes one client among several. |
| An API instead of direct mouse control | Seam 4 (the command list), offered over the network | The same commands the screen, the X1 and test scripts use. Candidates: OSC for controls, a WebSocket for state. |
| A stream of what the engine is doing | A data feed: clock, beat, bar, phrase, levels, per-stem levels, track and cue info | This is what lighting and visuals need. Small and cheap; UDP suits it. |
| Sends and receives | Seam 2 (insert slots and buses) | Audio in and out of the graph, to plugins or other apps. |
| Node workflows | Seam 2 made visible | The graph of processors, shown and editable as nodes. Later, once the graph exists. |
| Too many dials | Seam 3 (controls that describe themselves) | See below. |

**The controls problem.** Because every module lists its controls, hardware doesn't need one dial per control:
- **Focus mapping:** a small set of knobs (the X1's eight, for example) always drives whichever panel is open. Open the maximizer, and the same knobs are its controls.
- **A phone or tablet as the control surface:** a web page served by the engine, drawn from the same control lists. No hardware to buy.
- **Any MIDI or OSC controller** can be mapped once to "the focused panel", not to each module.

**Limits to be honest about:**
- The sound going to the mixer or PA stays inside the engine process, on the sound card. Sending live audio between apps over a network adds delay and dropouts, so the "stream" for other apps is data first, and audio only as taps for recording, visuals or a second room.
- A separate engine process means the app must cope with the engine restarting, and the engine must keep playing if an app crashes. That is a feature for gigs, and extra work.
- Order: the library first (step 1), then the command API (step 2), then the service and the data feed. The node view comes after the graph (step 3) exists.

## 10. One engine, many modules (added 13 Nov, V2.0 planning)

From the user's chat: V2 is "combine". "A DJ instance would be two components: the audio engine, and the DJ module." A synth module connects to the same engine too. Two computers can play on the same engine, or one PC with three monitors and three MIDI controllers plays three modules into one engine. The friend: maybe more components, "Engine, deck 1, 2, 3, 4, FX unit all packaged". "The point is it's extensible."

**The model.** Every module has two halves:

| Half | Where it runs | What it is |
|---|---|---|
| The sound half | Inside the engine, as components in its graph | A deck, an FX unit, a synth voice, a sampler, the mastering chain. This is seam 2's processors. |
| The control half | Anywhere: the same PC, another monitor, another computer, a phone | A screen and its controller mapping. It sends commands and shows the engine's state. This is seams 3 and 4. |

Splitting it this way is what makes "two computers on one engine" work: only small commands and state cross the network, never live audio, so there is no added delay in the sound.

**What follows from it:**

- **Components are the unit, not apps.** A deck, an FX unit, a mixer channel and a synth are each one packaged component. The "DJ module" is a preset: 4 decks, a mixer, FX units and the Traktor-style screen. A "synth module" is another preset on the same engine.
- **One clock for everything.** Every component reads the engine's clock, so a synth line, a drum pattern and two decks stay in time by design.
- **Several players at once.** The engine must know who controls what: each client claims components (this laptop has decks A and B, that one has the synth), and each MIDI controller is bound to one client. Two clients touching the same knob need a simple rule (last touch wins, with the other screen following).
- **The engine has no screen.** It runs as a service and keeps playing if any module's screen closes or crashes.
- **Routing between components** (a synth through an FX unit into a mixer channel) is the node workflow.

**What this adds to the plan (section 5):**

| After step | New piece | Size (rough) |
|---|---|---|
| 2 (command list) | The engine as a service with a network API; clients connect and see state | 2–3 weeks |
| 3 (processors) | Decks and FX units repackaged as components; the DJ module as a preset of them | 2–3 weeks |
| 4 (panels) | Multi-client rules: claiming components, controller binding per client, multi-window and multi-monitor | 2 weeks |
| 8 (audio to MIDI, sampler) | A first non-DJ module: a simple synth/sampler module | part of step 8 |

**Risks:**
- Repackaging the decks is the riskiest move in V2.0: the deck code is the most tested and the most gig-critical. It happens only in the V2.0 repository.
- Multi-client state is a real design job. Start with one engine and one client, then a second client that only watches, then shared control.
- Security: a network API on a gig laptop must be off by default and limited to the local network, with pairing.

## 11. Data streams and timing (added 13 Nov, V2.0 planning)

From the user's chat: the friend wants data sent "as low latency as possible", "definitely not encrypted or using handshakes like tcp/ip", and says most of this is already solved and only needs bringing into one solution. Their example (not a feature request): a group of phones on a local network all playing together in time. The user: the engine would process and buffer the audio while it waits for control signals, and "a module would hold two connections: a reliable one for what exists and what state is it in, and a fast lossy one for what's happening right now".

**Proposed choices** (all existing, open standards; none of it is new invention):

| Data | Transport | Standard to follow |
|---|---|---|
| Module to engine on the same PC | Shared memory with a lock-free queue, or a local socket | The technique Harvesta's screen and audio thread already use |
| Knobs, buttons, faders from another device | UDP, no handshake, one small packet per change | OSC |
| Clock, beat, bar, levels going out | UDP with timestamps, 50–100 times a second | The Ableton Link approach |
| "What exists, and its state", and commands that must arrive | A reliable connection (TCP, or a WebSocket for phones and browsers) | JSON or a compact binary form |
| Lighting | UDP | Art-Net or sACN |
| Live audio between machines | Later, wired networks only | AES67 |

**The rule that matters more than the protocol: timestamp everything.** Every device first agrees on a shared clock. Commands then say when, not "now": "start this loop at beat 65", "play this sample at clock time T". A message can arrive early over a slow network and still land exactly on time. This is also the answer to the phones example: devices that share a clock and are told "start this audio at time T" play together, however late each packet arrived. Each device buffers a little audio ahead for that.

**Two honest notes on the friend's wishes:**
- Handshakes: agreed for the fast stream. The reliable connection still needs one, once, when a module connects. It costs nothing afterwards.
- Encryption: it is not what makes a stream slow; lost packets and resends are. On a home or gig network the fast stream can go unencrypted. But the engine should still only accept modules that have been paired, or anyone on the venue's Wi-Fi could move a fader. Pairing happens once on the reliable connection.

**What the engine must do for this:** keep a master clock others can lock to; accept timestamped commands and apply them on the exact sample; publish its state at a steady rate; and buffer a few milliseconds ahead so that a late control message never causes a gap.

## 12. The latency challenge: two different problems (added 13 Nov, V2.0 planning)

The friend points at Sonos (speakers on a wireless network playing in sync) and VR headsets (movement in, picture and sound back, all under about 20 ms), and calls this "the big challenge that needs to be overcome". They are two different problems, and Combine Pro needs each in a different place.

| | Playing in sync (the Sonos kind) | Reacting instantly (the VR kind) |
|---|---|---|
| The question | Do all devices play the same moment together? | How long from a hand movement to the result? |
| How it is solved | A shared clock, timestamps, and a buffer of audio ahead. Delay doesn't matter; agreement does. | Short paths, small buffers, and prediction to hide what delay is left. |
| Difficulty | Well understood. | Hard, and the network sets a floor. |
| Where Combine Pro needs it | Several engines or speakers playing together; lighting and visuals on the beat; scheduled actions. | A knob, pad or key on one device changing sound that comes from the engine. |

**Rough delays for the second kind** (to be measured, not promised):

| Path | Typical delay |
|---|---|
| Controller on the engine's own PC (today's X1) | 1–3 ms, plus the sound card's buffer (about 10 ms on the DB2) |
| Another PC on a wired network | add 1–2 ms |
| Another device on good Wi-Fi | add 3–10 ms, with occasional spikes of 20–50 ms |

**How the design keeps this manageable:**
- The sound half of every module lives in the engine (section 10), so live audio never crosses the network. Only control does.
- Most DJ actions are quantised: loops, cues, sync and pattern steps land on the beat. With timestamps, a late message still lands exactly on time, so delay is hidden completely.
- Screens show their own knob moving at once, and the sound follows; a few milliseconds there is not felt.
- The one hard case is playing notes by hand in real time (a synth or pads) from another device over Wi-Fi. Answers, in order of effort: use a wired link; or connect that controller to the engine's PC; or, much later, run a small engine on the performer's device, locked to the main clock.

So the "big challenge" is real, but the two-halves design moves almost all of it into the well-understood kind. What must be proven early in V2.0 is a measurement: control-to-sound delay, local and over the network, on the Yoga.

## 13. Use existing tools directly (added 13 Nov, the user's decision)

The user: "this tool is for me to run personally.. i want to use all the tools directly, and only recreate where its absolutely necessary. how do we intergrate them seamlessly ?"

**What this settles.** Combine Pro is a personal tool and is never distributed. So open-source code under the GPL (Ableton Link, Mixxx code, Rubber Band, Snapcast and others) can be built in directly, and the "open or closed" question in section 7 is closed: private. The rule from earlier stands: nothing from Combine Pro ever goes out through the public Harvesta releases. Paid products are different: they are used with the user's own licence, as they are, never copied or reverse engineered.

**The order of preference for every feature: adopt, then wrap, then rebuild.**

| Way in | What it means | Use it for |
|---|---|---|
| Adopt (build the library in) | The tool's code runs inside the engine | Ableton Link (the clock), Signalsmith or Rubber Band (stretch), rekordcrate (rekordbox import), OSC and MIDI libraries |
| Host (plugins) | The engine loads the real product in a slot, in a separate process | Ozone Elements and any VST3 effect or instrument the user owns |
| Run beside (a helper program) | Combine Pro starts it, talks to it, checks it is healthy, and stops it | Demucs (as today), Snapcast (multi-room), slskd (Soulseek), audio-to-MIDI tools |
| Connect (a protocol) | Nothing installed; the engine speaks the standard | Ableton Live and phone apps through Link; TouchOSC or Open Stage Control as control surfaces through OSC; lighting through sACN or Art-Net; DJ gear through its link protocols |
| Rebuild | Our own code | Only the hub itself (clock, graph, command list, panels), and anything that has no usable tool |

**What makes it seamless is the hub.** The engine stays the one place that owns:
- the clock: it joins or leads a Link session, so every Link app is in time without set-up;
- the graph: a plugin, a helper's audio and a built-in effect are all just components in slots;
- the commands and state: every tool's controls appear in the same list, so focus mapping, panels and scripts work for all of them;
- the helpers: one "integrations" page shows each tool (found, version, running, healthy), starts and stops them with the engine, and the pre-gig check lists them.

**Costs to accept:**
- Every outside tool is something that can change, break or be missing. Each needs a version check and a fallback (bypass and keep playing).
- Anything that can crash runs in its own process.
- The gig laptop is offline: every tool must work without the internet, and installs happen at home with the user's OK.
- More tools means more processor load; each gets a measured budget on the Yoga.

### 13a. Correction, same day: one program, their code built in

The user: "when i say use the tools directly.. i mean incorporate their code as elements into the modules and engine. i dont want a mix of disjointed tools loading on my laptop."

So the table above changes. "Run beside" and "Connect to a separately installed tool" are no longer ways in. The rule is now:

| Kind of tool | What we do |
|---|---|
| Open source (any licence, GPL included, since Combine Pro is personal) | Build its code into the engine or a module as a component. One install, one program. |
| Open source, but written for another platform or language (for example a .NET or Python program) | Port the part we need, or use an equivalent library that can be built in. If neither is sensible, leave the feature out or rebuild it; never ship a second program the user has to see or manage. |
| Closed commercial products (Ozone, Ableton Live, Melodyne) | Their code can't be built in: there is no source, and their licences forbid copying or reverse engineering. Use an open-source equivalent built in. Optionally, later, a plugin slot that loads the user's own licensed plugin inside Combine Pro's window. |

**One program can still protect itself.** Heavy or risky work (stem separation, plugin code) may run in a hidden worker that is Combine Pro's own program started a second time, as stem separation already does in Harvesta. The user installs and sees one app; a crash in the worker never stops the music. This is not a separate tool.

**Open-source building blocks to build in (candidates; each to be checked by Dev for quality, licence and build effort before it is chosen):**

| Need | Candidate code |
|---|---|
| Shared clock | Ableton Link |
| Time-stretch | Signalsmith Stretch (in use), Rubber Band |
| Stems | HT-Demucs models on ONNX Runtime (in use) |
| Audio to MIDI | Spotify's basic-pitch model, run on the same ONNX Runtime |
| DJ engine parts, library, controller mappings | Mixxx code |
| Mastering: EQ, multiband dynamics, limiter, imager, saturation | Open-source plugin DSP such as LSP, Airwindows, Calf, x42; Matchering for matching a reference track's tone and loudness |
| Multi-room playback in sync | Snapcast's method, built in |
| Control surfaces and lighting | OSC, RTP-MIDI, sACN and Art-Net libraries |
| rekordbox import | rekordcrate |
| Soulseek | A native client built in (slskd is a .NET program and can't be) |

**What this costs:** every block built in is code we then own: it must compile on Windows with the rest, be updated by us, and be tested. That is the price of "one program", and it is why each block is checked before it is chosen.

## 14. Keep it simple, and record the performance (added 13 Nov, V2.0 planning)

From the user's chat with their friend:
- A warning against over-engineering: "what you have is good enough and you just need to work on separating the components. Making the core audio engine really stand alone and all the DJ stuff is bolted on and talks to the core. No real change outside of making it all out of components that can be re arranged."
- Extensibility should be cheap: why can't DJ software "be extended with a simple script or something?" (their example: numbering beats 1, 2, 3, 4 in a grid, which Harvesta v1 already does).
- A new idea: you jam on tracks with loops and filters, and instead of only recording the sound, the software captures the controller signals and replays them later. The user: "the raw file plus the controller signals", "like ableton".

**What this changes in the plan.**

1. **The order of work puts separation first and the network last.** Steps 1 to 4 of section 5 (engine library, command list, processors, panels) are exactly "separate the components". The service, the network API, several players and the data streams (sections 9 to 12) come only after that, and only as far as the user needs them. This is the guard against rabbit holes.

2. **Scripts.** Once every action goes through the command list (seam 4), a small script can do anything a hand can: react to a beat, a cue or a track load, and send commands. The V2 backlog rejected scripting for controller mappings earlier (V2-051); with the command list it becomes cheap, so it is worth a second look as "scripts on the command list".

3. **Performance capture: record the commands, not just the sound.** Every command already carries a time. If the engine stores them against the beat clock, a jam becomes a small file: which tracks, plus every play, cue, loop, fader, filter, stem and effect move, each with its beat time. Then:
   - **Replay:** load the file and the engine plays the jam again, live, from the original tracks.
   - **Edit:** move, delete or redo any move afterwards, because they are separate events, not baked into audio.
   - **Render:** offline rendering (seam 4) turns it into an audio file faster than real time, and the mastering chain can be changed after the fact.
   - **Build a new track out of others:** the friend's example, soul tracks turned into a house track, is one performance file replayed.

   What it needs from the engine: the same commands must give the same sound every time (no randomness that isn't recorded, effects that start from a known state); tracks must be found again even if they move (a content fingerprint, V2-017); and the file must say which version of each effect it was made with.

   This is the small step from "DJ software" towards an arranger, and it falls out of the seams almost for free. Serato's Flip (V2-040) is a tiny version of the same idea.

## 15. The engine's own screen: a mixing console (added 13 Nov, V2.0 planning)

The user: "I like the look of ableton live.. the master mixing deck look. I am considering this look and concept for the core audio engine."

**Why it fits.** A mixing console is the natural picture of the engine in section 10, one column per thing that makes or carries sound:

| On the console | In the engine |
|---|---|
| A channel strip (one column) | One component's output: a deck, a stem, a sampler, a synth, an input |
| The device chain on a channel | That channel's insert slots (seam 2): effects, plugins |
| Sends and return channels | Buses: shared effects that several channels feed |
| The main channel | The master bus, with the mastering chain and the limiter |
| Cue/headphone switch per channel | The monitor bus |
| Meters, fader, pan, mute, solo | The controls every component lists (seam 3), so strips draw themselves |
| Tempo, time and transport along the top | The engine's clock |
| Routing choosers ("audio from", "audio to") | The graph's connections; the node view is the same thing drawn as boxes and wires |

So the engine gets one honest screen: everything that is sounding, where it goes, and what is on it. Modules (the DJ decks, a synth, Crate) keep their own screens and show up here as strips.

**What to take, and what not.** The console layout itself (strips, sends, returns, a main channel) is a decades-old convention shared by every mixer and audio program. Combine Pro takes the concept and designs its own look for it. It does not copy Ableton's artwork, icons, colours or exact screen.

**Design questions for later (not decided):**
- Does the DJ module keep its own Traktor-style mixer, with the console as a second "engineer's view", or does the console replace it?
- External mixing (the DB2): each deck's strip then ends at a hardware output, and the main channel only carries the recording. The console should show that plainly.
- How many strips fit a laptop screen: stems as four narrow strips under a deck, or folded into it?
- Clip slots (Live's grid of clips above the mixer) are a separate idea. They would be the home for Remix Decks, samples and performance capture (V2-065), if wanted.

## 16. The stage: one core, many performers (added 13 Nov, V2.0 planning)

The user: five people on stage, each at their own laptop (Ableton, a DJ module, rekordbox, a keyboard, anything). A side laptop is the core: the audio engine, the clock, and the mixing desk. It pulls in audio from every laptop, mixes and masters it, and sends it through one sound card to the main sound system. It may have its own controller for aligning, tuning and mastering. "Visually the concept should represent that. Logically, the concept should align to that."

**What this changes.** Section 10 kept live audio off the network: every module's sound half ran inside the engine. That still holds for Combine Pro's own modules. But other people's tools (Ableton, rekordbox) make their sound on their own laptops and can't be moved into the engine. So the core needs a second kind of source:

| Source | Where its sound is made | How it reaches the console | Timing |
|---|---|---|---|
| Built-in component (deck, synth, sampler on the core) | Inside the engine | Directly | Sample-accurate |
| Remote performer (any app on another laptop) | On that laptop | Audio over the wired network, one strip per laptop (or per stereo pair) | A fixed, known delay, the same for everyone |
| Combine Pro module on another laptop | Inside the engine (section 10) | Only control crosses the network | Sample-accurate |

On the console all three look the same: a strip with a name, a meter, its inserts, sends and fader. A remote strip also shows connection, delay and clock drift.

**How it works, step by step.**

1. **One clock for the stage: Ableton Link.** The core leads a Link session. Ableton, rekordbox, Traktor, Serato and many synth apps already speak Link, so every laptop follows the same tempo and beat with no set-up. Combine Pro modules use it too. Link covers tempo and beat position, not the audio itself.
2. **Audio over a wired network.** Each performer laptop sends its master output to the core as uncompressed audio packets, stamped with time. The professional standard is AES67 (Dante is the closed version of it); simpler open options exist (JackTrip, SonoBus, VBAN). It has to be wired: Wi-Fi adds spikes of 20–100 ms and drops packets, which you hear as clicks on the PA.
3. **Getting the audio off a closed app.** Ableton can host a plugin, so a small "send to core" plugin on its master track works. rekordbox and most DJ apps can't host plugins, so the laptop needs either a virtual sound card that sends to the network (AES67 and Dante offer these, mostly paid) or a small sender that records the laptop's own output (Windows loopback; easy, but it adds about 10–20 ms). This is the one piece that runs on other people's laptops. It belongs to them, so it doesn't break the "one program" rule for the user's own laptop.
4. **The core lines everyone up.** Each laptop's sound card runs on its own crystal, so over an hour they drift apart by a few samples a second. Each input strip has a small buffer and a drift corrector (fine resampling) that locks it to the core's sound card. Every input then plays out at the same fixed delay behind the clock, so the beats of all five laptops land together on the PA.
5. **Mix, master, out.** The console mixes the strips; the main channel runs the mastering chain (seam 2); one sound card feeds the PA. The core's controller drives the console through focus mapping (section 9).

**Latency: what each person hears.** Each performer monitors their own laptop in headphones, so they hear themselves instantly. The PA plays them a little later:

| Step | Rough delay (to be measured) |
|---|---|
| Performer's sound card buffer | 3–6 ms |
| Network, wired, plus the core's safety buffer | 2–6 ms |
| Core's sound card buffer | 3–6 ms |
| **Total, performer to PA** | **about 8–20 ms** |

That is like standing 3 to 7 metres from your own speaker, which musicians are used to. With Link, everyone's beat is also late by that same amount, so the band stays in time. Link lets each app set an output delay, and setting it to the stage delay puts each laptop's beat exactly on the core's beat. Two things to watch: live singing or guitar through a laptop (keep that laptop's buffers small, or plug that player straight into the core's sound card), and Wi-Fi (not for stage audio).

**What the core must have (on top of sections 9–15):** network audio inputs as components; a jitter buffer and drift corrector per input; one fixed stage delay for all inputs; Link leader; a per-strip status (connected, delay, drift, packet loss); and if a laptop drops out, its strip goes quiet and comes back without a click, while the rest keeps playing.

**What we'd build and what we'd adopt** (section 13a's rule): Link and an AES67 or JackTrip-style receiver are built into the engine; the console, strips, drift correction and stage delay are ours (the hub); the send-to-core plugin and the small sender for other laptops are ours too, kept tiny.

**Honest limits:**
- **Hardware.** A wired stage needs a network switch and an Ethernet cable per laptop, plus USB-Ethernet adapters for laptops without a built-in port (check the Yoga's). That goes against the no-new-hardware rule, so it is the user's call when this is built. Without it, the fallback is how stages do it today: each laptop's audio interface plugged into the inputs of a multi-input sound card on the core. The core does the same job, only the cables are analogue.
- **Other people's laptops.** Installing a sender (and on some, a virtual sound card) on each performer's laptop needs their OK and a test before the show.
- **Order.** This comes after seams 1–4 and the console (V2-066). The first test is cheap: two laptops, one wired cable, measure the delay and the drift (V2-064).

## 17. One laptop first, the stage later: the order of expansion (added 13 Nov, V2.0 planning)

**User decision, 13 Nov, verbatim:** "We need to assume that doing any live performance, even in practice, will be cabled in on a wired switch, on a wired network." So the stage (section 16) is designed for a wired switch; Wi-Fi is never used for stage audio. The user is torn between "a single device instance with maybe two users at a single laptop", with several screens and MIDI controllers, and "a multi-laptop, multi-user, full expansion, live performance on stage network".

**Answer: both, in that order, on one architecture.** The single laptop is not a separate design. It is the stage with the network taken out. If the boundaries are drawn right from the start, each stage adds a transport, not a rewrite.

| Stage | What you get | What it adds | Feasible when |
|---|---|---|---|
| A. One laptop, several users | 2 users, each with their own screen(s), controller(s) and headphone cue; one engine, one clock, the console | Users (who owns which components), controller binding per user, several windows across monitors, a cue bus per user | Right after seams 1–4 and the console (V2-066). Mostly local work; no network. |
| B. Combine Pro on several laptops | A second laptop runs a Combine Pro module (a DJ module, a synth) against the core's engine | The engine as a service and the network command API (V2-061, V2-063); only control crosses the network | After A. Sound stays in the core, so latency is small (section 12). |
| C. Any app on any laptop | Ableton, rekordbox and the rest as strips on the core | Network audio inputs, drift correction, the fixed stage delay, the senders (section 16, V2-067) | After B, or beside it. The hardest stage. |

**Why A first.** It runs on what exists (the Yoga, the X1s, a second monitor), it is the biggest step towards the stage, and it can be played with this year. Almost all of A is also needed by B and C: users, binding, claiming, the console. A cheap early test for C can still run in parallel: two laptops, one cable, measure the delay and drift (V2-064). That tells us early if C is realistic, without building it.

**What it changes in the architecture.** The four seams stay. Five rules are added now, so A doesn't paint us into a corner:
1. **Every screen is a client, even on the same laptop.** Screens and controllers talk to the engine only through the command list (seam 4). On one laptop the transport is shared memory; on the stage it is the network. The client code is the same.
2. **A "user" exists from day one.** Each user owns components (decks, synth, FX units), controllers and screens. Single-user is just one user.
3. **Inputs are components.** A deck, a sound card input and a network stream from another laptop are all sources that feed a strip. C then adds one new source type.
4. **Commands carry time.** Every command is stamped against the engine clock, even locally (section 11). Over a network, nothing else changes.
5. **The clock is Link-compatible from the start.** The engine's clock can lead a Link session even in stage A, so other apps can join later without a new clock.

**Limits of stage A, honestly:**
- **Headphones per user** need a sound card with a spare output pair for each user's cue. The DB2 gives one cue path, so a second user's cue needs an output to be checked or a second sound card.
- **Processor load:** two users means more decks and effects on one laptop. Budget on the Yoga (HV-086, low-spec target).
- **Screens:** a second monitor per user, or a split screen.

## 18. First use case and module charters (added 13 Nov, V2.0 planning)

The user's first use case is three DJs, each on their own laptop with their own controllers and mixer, connected to one core that mixes them to the PA. Full write-up, charters for each module and small releases: [MODULES-v2.md](MODULES-v2.md).

What it changes here:
- **The engine runs on every laptop, in two roles.** Section 10 put every module's sound inside the core. That doesn't fit DJs with hardware mixers (the DB2, a Pioneer DJM): their mix happens on their own desk. So each DJ laptop runs the engine as a deck engine, and the core runs the same engine as a mix engine.
- **Network audio is needed in the first use case,** but only between our own programs: the DJ module sends its master to the core and gets the program mix back. The third-party senders of section 16 stay later.
- **Order decided (user, 13 Nov):** "2 people on the 1 laptop, and then do the 3GG setup as the next test." Stage A first, then UC-1. Section 17's five rules still hold.
- **Master controls:** one shared window (tempo, DJ levels, master level, status; DJs mix themselves in and out), held only by the core and mirrored on every laptop, with roles (master, DJ, watch). See MODULES-v2.md.

## 19. Three tranches: v1, v2, v3 (added 13 Nov, the user's split)

The user, via Reqs, verbatim: "version 2 may need to be split into version 2 and version 3, with version 2 being all of the new features and additional features, really focused on single laptop, single user, with version 3 being multi-laptop, multi-user. So we need to split the requirements across those three tranches."

| Tranche | What it is | Sections of this document |
|---|---|---|
| v1 (Harvesta) | Traktor parity, as close as we can get | 2, 3, step 0 of section 5 |
| v2 (Combine Pro) | Every new feature, one laptop, one user: the four seams, components and presets, focus mapping, the console, deck types and decks E to H, mastering, performance capture, Crate, building open-source code in | 4, 5, 6, 13a, 14, 15, and the single-laptop parts of 10 |
| v3 | Several users and several laptops: the engine as a network service, several players, network data streams and audio, the stage, UC-1, master controls, session set-up | 9, 11, 12, 16, 17 (stages A to C), 18, and the multi-client parts of 10 |

**What v2 must still do for v3's sake** (cheap now, expensive later): the five rules of section 17. Every screen is a client of the engine through the command list; a "user" exists even when there is only one; inputs are components; commands carry clock time; the clock is Link-compatible. None of these shows on screen in v2.

**What moves:** stage A (two people on one laptop) was set by the user as the first multi-user step before this split. Under "single laptop, single user" it is the first step of v3, not part of v2. Confirmed by the user, 13 Nov: "Yes, that's correct."
**Last on the roadmap (user, 13 Nov):** connecting applications we don't control (stage C of section 17, section 16, the bridge V3-007) waits until the end, v3 or later: "We have to focus on the modules that we do create."

Backlogs: BACKLOG-v2.md and BACKLOG-v3.md.

## 8. What I did not check

- I read structure, seams and key files, not every line of 81,700.
- The sizes in section 5 are my rough estimates, not Dev's. Dev should size each step before it starts.
- The VST3 licence terms for a plugin host: Dev to confirm before step 7.
- Whether Ozone's full chain fits the Yoga's processor next to 4 decks: to measure at step 7.
