# One API across Combine Pro, and an MCP server on top of it

Design study, 13 Nov 2026 (V2 planning). Names as in [NAMES-v2.md](../../requirements/NAMES-v2.md). Nothing here is built or agreed. It answers the owner's question: "While Trellis does its thing and scripting does its thing, and we have a series of commands, I'm wondering if it would be worthwhile producing either some sort of API across this tool set or an MCP server for added flexibility and interactivity."

How to read the marks: **[confirmed]** = read from a primary source today (list at the end). **[general knowledge]** = from my background knowledge, not checked today. **[assumption]** = my design choice or guess, for the owner and Dev to confirm. Effort sizes use the roadmap scale: S days, M 1 to 2 weeks, L several weeks, XL a month or more. Sizes are guesses; Dev has not reviewed them.

## Summary (10 lines)

1. Yes, it is worthwhile, and it is cheaper than it sounds: the API is not a new project. It is the command list (backbone decisions 1 and 4) given a name, a machine-readable description and a few doors.
2. Build ONE API, called **Combine API**: commands (do), state queries (ask) and events (watch), all time-stamped against the engine clock.
3. The screen, blocks, scripts, other local programs, a phone and (in v3) other laptops all use that same API. They differ only in the transport, never in what they can say.
4. The engine generates a **manifest** (a full machine-readable description of the API). Docs, script bindings, OSC addresses, the MCP tool list and test tools are all produced from it. This is the single most valuable piece.
5. Permissions are built in from the first version: scopes (observe, control, library, admin), per-client pairing, a gig lock enforced by the engine itself, an audit log, rate limits. The audio thread and music-file writes are never reachable.
6. Transports: v2 local = a Windows named pipe carrying JSON-RPC 2.0, plus a localhost WebSocket for browser pages and OSC over UDP on loopback for fast controls. v3 network = WebSocket (reliable) plus UDP (fast, lossy). gRPC is not recommended.
7. MCP is a good fit: its current spec revision (2026-07-28) is stateless JSON-RPC with tools, resources, prompts and a Tasks extension, and it can run over a plain byte stream such as a pipe. It is a thin adapter on the Combine API, never a second path.
8. Build the MCP server as an optional module that is the same program started in a quiet mode (`--assist`, no window), so the "one program" preference holds. Read-only first; writes only as drafts the user approves; blocked entirely under gig lock.
9. Order: rules and manifest at stage 1, local transport and scopes at stage 2, MCP read-only after Crate (stage 4), MCP write tools with Trellis and scripts (stage 6 to 9), network transports at stage 11. Total new work roughly 6 to 9 weeks spread over the roadmap; none of it on the critical path.
10. Names proposed: **Combine API** and **Combine Assist** (the MCP server). Farm-theme alternative for the latter: **Farmhand**. No trademark check done (rule: not investigated).

---

## 1. What "an API across the tool set" would be

### 1.1 The idea in one paragraph

The accepted backbone says: one state, changed only by commands; every command stamped with clock time; parts talk by messages. If that is true, an API already exists inside the engine. It has three verbs:

| Verb | Meaning | Examples (plain words) |
|---|---|---|
| **Do** (command) | Ask the engine to change something, now or at a stated time | Play deck 2 at the next bar. Set the filter to 40 percent. Save this Trellis lane. |
| **Ask** (state query) | Read the current value of something | Where is deck 1? What is the master tempo? Which tracks in this playlist have no grid? |
| **Watch** (event subscription) | Be told when something changes or happens | Every beat. A track was loaded. A block went over its time budget. |

"An API across the tool set" means every module and block (engine, Harvesta, Crate, Trellis, scripts, the Kit's blocks) publishes its commands, state and events into this one list, under its own namespace, and every client uses that list.

### 1.2 One API, several doors

The four audiences the owner named are the same API reached through different transports. They are not four APIs.

| Audience | Door (transport) | Stage | What is different |
|---|---|---|---|
| (a) Blocks and modules, in process, through the Kit | In-process message queue (the same messages as every other door, no serialisation) | v2, stage 1 and 5 | Fastest; trusted by default; still scoped to the module's own namespace plus what its manifest declares. |
| (b) Scripts (V2-087) | In-process, through generated bindings (a script sees the command list as ordinary functions and the state as values) | v2, stage 5 | A script has a scope list in its own manifest; time budget; no file or network access. |
| (c) Other local programs on the same laptop | Named pipe (JSON-RPC 2.0), localhost WebSocket, loopback OSC | v2, stage 2 | Needs a pairing token; off by default for anything but the Console. |
| (d) Other laptops, phones, lighting (v3) | WebSocket (reliable) plus UDP (fast, lossy) over the wired or local network | v3, stage 11 | Pairing mandatory; clock offset estimated by Combine Link; roles from the master controls. |

**Why one API and not several** (reasons, in order of weight):

1. **Backbone decision 1 already forbids a second path.** If scripts, controllers and the network each had their own way in, "nothing changes any other way" would be false, and undo, capture and tests would each miss some of the changes.
2. **Every added door costs a fixed amount, not a new design.** A door is: framing, authentication, encoding. The meaning (names, types, scopes, timing) is shared.
3. **Parity for free.** Anything the screen can do, a script or an assistant can do, and the reverse. The user's own words on scripting (MODULES-v2.md, "Scripting"): nothing a script does is possible only by script, and nothing the screen does is closed to scripts.
4. **The Console proves it.** Roadmap stage 2 builds a second screen that only watches. If that Console is written as an ordinary client of the local door, the API is tested by a real client at the first possible moment.

**The dogfooding rule [assumption, recommended]:** Harvesta's own screen and the X1 controller code must use the same API (in process). A test lists every command the screen can send and fails if one is not in the manifest. This keeps "no second path" true as the code grows.

### 1.3 What the API covers (namespaces)

| Namespace | Owner | Contents (examples) |
|---|---|---|
| `engine` | Combine Engine | Clock, tempo map, transport, mixer, buses, slots, meters, overload counters, flight recorder |
| `deck` | Harvesta (and deck blocks) | Load, play, cue, loop, sync, pitch, key lock, per-deck effects, stems |
| `harvesta` | Harvesta | Module-specific things: layouts, browser panel state, focus mapping |
| `crate` | Crate | Library queries, playlists, tags, grids, cues, missing files, analysis jobs, export packs, backups |
| `trellis` | Crate (storage) and Harvesta (playback) | Record, lanes, versions, clean/overlay switch, drafts |
| `script` | Scripting runtime | List, enable, reload, logs, script settings |
| `block.<name>` | Each block | Its own control list (published through the Kit) |
| `system` | Engine | Modes (edit, rehearse, perform), gig lock, pairing, scopes, audit log, API version, manifest |
| `hub` | Combine Hub | Read-only: what is installed and its version. Install and update stay in the Hub, never through the API. |

### 1.4 How things are named

| Thing | Rule | Example (described in words) |
|---|---|---|
| Namespace | Lower case, one word, owned by exactly one module or block | `deck`, `crate`, `trellis` |
| Command | `namespace.noun.verb`, lower case, dotted; the target (which deck, which track) is a parameter, not part of the name | "deck, play" with parameter deck = 2 |
| State path | A tree that reads like a path: namespace, then the thing, then the property | "deck 1 position", "engine clock tempo" |
| Event | `namespace.noun.happened` style names, subscribed by pattern | "all beat events on deck 1" |
| Parameter | Typed, with unit and range stated in the manifest; times always say whether they are samples, beats or seconds | Filter amount 0 to 1; position in samples |
| Stability | A name never changes meaning. If the meaning must change, a new name is added and the old one is marked deprecated. | |

This follows the model the project already chose for scripting: Mixxx's control bus is a published list of named controls (MODULES-v2.md, "Scripting", from the Mixxx study). Combine Pro keeps the idea and adds types, scopes, time and events.

### 1.5 Versioning

| Level | Rule |
|---|---|
| API version | Major.minor. Minor = additions only. Major = a removal, which is avoided. The engine reports the range it supports; a client states the version it was built for; a mismatch gives a clear refusal, not a guess. (OBS Studio's WebSocket does the same: the server announces an RPC version, the client requests one, and the connection is refused if unsupported **[confirmed]**. MCP's current revision does it per request with a protocol-version field **[confirmed]**.) |
| Per command | Each entry in the manifest carries `since` (version added), `deprecated` (version and replacement), and `stability` (stable, preview). Preview commands may change; stable ones may not. |
| Module namespaces | Versioned with the module and checked against the Kit's contract version (V2-070 rule 3). A module's commands appear in the manifest only while the module is loaded. |
| Unknown things | Unknown fields are ignored. An unknown command is a clear error. A client never breaks because the engine is newer. |
| The manifest itself | Has a content hash. A client can cache it and ask "has it changed". |

### 1.6 The manifest: one source for everything

The engine builds a machine-readable description of the whole API from the command registry itself (not written by hand beside it). Each module and block registers its commands, state and events with their types, so the description cannot drift from the code.

What the manifest holds, per item: name, namespace, owner, plain-language help text, parameter types, units and ranges, result type, the **scope** needed, the **timing class** (see 1.8), whether it may run during a performance (`gig-safe` flag), whether it changes the library (`writes-library`), whether it can be undone, a rate class, `since` and `deprecated`.

What is generated from it:

| Output | Used by | Notes |
|---|---|---|
| Reference documentation (web page and Markdown) | People, and the assistant | Rebuilt on every release; cannot be stale. REAPER does the same: its script API documentation can be generated by REAPER itself from the running program **[confirmed]**. |
| Script bindings and type hints | Scripting (V2-087), editor completion | Replaces a hand-kept list like Mixxx's control list. |
| OSC address list | Controller and surface makers | Mechanical mapping from state paths and commands to addresses. |
| MCP tool, resource and prompt lists | Combine Assist | The tool descriptions the AI reads are the manifest's help text, so improving the text improves every consumer. MCP tools carry input and output schemas written in JSON Schema **[confirmed]**, so the manifest should use JSON Schema for types. |
| Test tools | Test bench (V2-070), replay tests (V2-052) | Property checks (every command rejects out-of-range input), contract tests, recorded-session replay. |
| Pairing and scope screens | Settings | The user sees what a client asked for in plain words. |
| Compatibility report | Hub | "This script needs commands this build does not have." |

A format such as OpenRPC could carry the description **[general knowledge, not checked]**; the choice can wait. The key decision is that a manifest exists and is generated.

### 1.7 Permissions and scopes

**Scopes** (what a client may do). Four, additive:

| Scope | Allows | Typical holders |
|---|---|---|
| `observe` | Read state, subscribe to events, read the library, read logs and the manifest | The Console, a lighting program, a phone display, an assistant by default |
| `control` | Send live commands: play, filters, effects, loops, tempo | Controller mappings, scripts, a phone surface, a trusted local program |
| `library` | Change Crate data: tags, playlists, grids, cues, Trellis lanes, run analysis, build export packs | The assistant (only through drafts, see section 3), Crate itself |
| `admin` | Pairing, scope grants, API settings, gig lock on and off, module on and off | The user only, from the screen, never from a remote client |

Rules [assumption, recommended]:

1. **Per client, never global.** Every client has its own identity, its own scope list and its own rate limits. Revoking one client leaves the others alone.
2. **Pairing.** A new local program or device is paired once, by the user, on the screen: the user sees the client's name and the scopes it asks for, and approves. The result is a token stored with user-only file permissions. The existing plan already says modules must be paired and that pairing happens once on the reliable connection (ARCHITECTURE-platform.md section 11, V2-061). The same applies to the local door.
3. **Least privilege by default.** A new client gets `observe`. More is granted by the user, per client, and can expire (for example "this session only").
4. **Scripts declare scopes in their manifest**, shown when the user enables them (the same "declare, then the app draws the page" pattern as script settings).
5. **Roles in v3** (master, DJ, watch, from the master controls design) map onto scopes: watch = `observe`; DJ = `observe` plus the `control` commands the master opened; master = all but `admin` on remote laptops.
6. **The gig lock is enforced by the engine, not by the clients.** When the engine is in `perform` mode (or the Hub's gig lock is on), commands that are not flagged `gig-safe` are refused whoever sends them, and `library` and `admin` scope commands are refused outright. The check lives in the one place all doors share, so no adapter (including the MCP one) can forget it. **[assumption]** The Hub's "gig lock" is currently defined as freezing updates; this design widens the engine's performance mode to be the same switch, or a linked one. To confirm.
7. **Audit log.** Every command that changes anything is logged with: who (client id and name), when (clock and wall time), what (command and parameters), result, and an undo group id. The log is readable through `observe`. It is separate from the flight recorder (which keeps the last minute of timings), but can share its format.

### 1.8 Time-stamped commands, and rate limits

**Timing.** A command carries a `when`, in one of these forms:

| Form | Meaning |
|---|---|
| now | As soon as the engine can apply it (the engine applies it at the start of the next audio block) |
| at clock time | An absolute engine time in samples |
| at beat | A position in beats on the timeline |
| next boundary | The next beat, bar, phrase or "in N beats" |

plus an optional `deadline`: if the engine cannot apply the command in time, it either applies it late, drops it or refuses it (the client chooses per command; the default for musical actions is drop). The reply says which happened. Clients on the same laptop mostly use "next boundary". Clients on another laptop use absolute times once Combine Link has given them a shared clock (TECH-STRATEGY section 2, decision 2; ARCHITECTURE-platform.md section 11). **Priority when two sources set the same control at the same moment** is already decided for scripts and Trellis: the hand wins, then Trellis, then a script (MODULES-v2.md, "Scripting"). The API extends that: hand, then Trellis, then script, then any other client, then the assistant.

**Rate limits [assumption: numbers are first guesses to be measured].**

| Kind | Rule |
|---|---|
| Continuous controls (a fader moved by a person) | Latest value wins. The engine coalesces bursts to one value per audio block. This follows the fast-stream rule already recorded (IR-164: latest-value-wins for continuous controls; state changes repeat until acknowledged). |
| Discrete commands | Token bucket per client (for example a burst of 50, then 20 per second). Over the limit gets a clear "slow down" reply, not silence. |
| Library writes | A lower limit, and they are queued and run in the background, never on a thread that feeds the sound. |
| Event subscriptions | Each subscription states a maximum rate. State feeds are capped (for example 60 per second for position, 30 for meters). High-volume streams (levels, per-stem meters) must be asked for explicitly, as OBS does for its high-volume events **[confirmed]**. |
| Long jobs | Analysis, grid fixing and exports are **jobs**: the command returns a job id at once, progress arrives as events, and the client can cancel. MCP's Tasks extension has the same shape (a durable handle, polling, status values, cancel) **[confirmed]**, so the mapping is direct. |

**Undo.** Because all changes are commands, a client's changes can be grouped (an "assistant session" or "script run" group) and undone as one. This is the backbone decision's promise, kept visible.

### 1.9 What must never be exposed

| Never | Why |
|---|---|
| The audio thread, its buffers or its locks | A client must never be able to make the sound late. Commands go through the lock-free queue; the audio thread never waits for a client (backbone rule, already how Harvesta works). |
| A command that deletes, moves or renames a music file | Rule 4 of the common rules and the user's hard rule. The command does not exist at all. It is not "refused for most clients"; there is nothing to call. |
| A command that writes into a music file or its tags | Same rule. Edits make new files or edit lists. |
| File system writes outside Crate's rules | Writes only reach Crate's store, the export folder the user chose, and the script and Trellis folders. No client passes a free path to write to. Reads of music files are for analysis inside Crate only. |
| Running programs, shell commands, arbitrary loading of code | Scripts run in the sandbox; plugins load only through the adapter (V2-073) and only by user action. |
| Install, update or remove modules | Stays in the Hub (the Hub is "never running during a performance"). The API can read what is installed. |
| Granting scopes, pairing, turning the API on, turning the gig lock off | `admin`, from the screen only, never from any client including a paired phone. |
| Secrets | Pairing tokens are never returned by any query. |
| Block internals that are not in the block's published control list | The Kit's contract: only declared controls are reachable. |

---

## 2. Transports

### 2.1 What the choice has to satisfy

1. Fit the **two-connection rule** (owner's words, V2-063): a reliable connection for "what exists and what state is it in", and a fast lossy one for "what is happening right now".
2. Be simple to build in Rust, to debug, and to describe in the manifest.
3. Work from browser pages and phones (v3) with no app to install.
4. Cost the audio thread nothing. All transports end in the same message queue.
5. Be safe on a laptop that may be on a venue Wi-Fi.

### 2.2 The options compared

| Option | Speed | Simplicity | Tooling | Browser | Fit with two connections | Verdict |
|---|---|---|---|---|---|---|
| **Shared memory with a lock-free queue** | Best | Hard to debug; Windows-specific details | None outside our own | No | Fast side, local only | Keep for the data feed on one laptop (already in V2-063). Not a general API door. |
| **Named pipe (Windows) or Unix socket, carrying JSON-RPC 2.0 messages** | Very good locally (no network stack) | Simple; one connection per client; Windows named pipes have user-level access control | JSON-RPC is a small, old, well-known spec **[general knowledge]**; easy from Python, JavaScript, C# and others | No | Reliable side, local | **Recommended v2 local door.** |
| **WebSocket (localhost in v2, network in v3), carrying the same JSON-RPC messages** | Good; one open connection, no per-message handshake | Simple; well supported libraries | Excellent; browser developer tools show the traffic | **Yes, native** | Reliable side (state, commands that must arrive, events) | **Recommended** for browser pages, phones and the Console if it is a web page; the network door in v3. Must check the `Origin` header and bind to loopback locally (the same rules MCP's HTTP transport uses against DNS-rebinding attacks **[confirmed]**). |
| **OSC over UDP** | Excellent: tiny, no handshake, no resend | Very simple to emit; no types beyond a few; no reply guarantee | Every DJ, VJ and lighting tool and many controller apps speak it **[general knowledge]** | No (browsers cannot send UDP; needs a relay) | **Fast lossy side** exactly (already proposed in ARCHITECTURE-platform.md section 11) | **Recommended** for fast controls and the data feed, both loopback in v2 and network in v3. Addresses are generated from the manifest. Latest-value-wins semantics. |
| **JSON-RPC 2.0 as the message format** (over any of the above) | n/a (a format, not a pipe) | Request, response, notification, error code: nothing else | Huge | Yes | Both sides | **Recommended as the one message format.** MCP uses it too **[confirmed]**, so the MCP adapter becomes almost a pass-through. |
| **gRPC** | Good | Heavy: needs generated code, HTTP/2, a code generator in every client's build | Strong for service-to-service work **[general knowledge]** | Not directly (needs a translating proxy, "gRPC-Web") **[general knowledge, not checked]** | Streams fit, but lossy fast channel does not | **Not recommended.** It would make every small script, phone page and hobby tool harder to write, for speed we do not need. Keep it as an option for a later, special-purpose service only. |
| **Plain HTTP request/response (REST)** | Fine for queries | Simple | Best | Yes | Reliable side only; no push | Acceptable for the read-only manifest and documentation pages. Not the main door (no events). |
| **MessagePack or CBOR instead of JSON** | Smaller, faster | Adds a decoder | Good | Needs a library | Either | **Optional second encoding**, chosen at connection time, with JSON as the default. OBS WebSocket offers exactly this (JSON by default, MessagePack on request) **[confirmed]**. Add only if measurement shows JSON is too heavy for a state feed. |
| **MIDI / HID** | Excellent | Fixed message shapes | Hardware | No | n/a | Not part of the API. They are devices; mappings turn them into commands (V2-054). |
| **Art-Net / sACN** | Excellent | Specialised | Lighting tools | No | Fast side | A data-feed output for lighting (V2-063 v3 part), not a command door. |

### 2.3 Recommendation

| Layer | Choice |
|---|---|
| Message format | JSON-RPC 2.0 messages, JSON by default; MessagePack optional later |
| v2 local reliable door | Windows named pipe, one message per line (the same framing MCP's standard input and output transport uses; MCP's own guidance is that custom transports over a byte stream should reuse that framing **[confirmed]**). Plus a WebSocket on 127.0.0.1 only, with Origin checks. |
| v2 local fast door | OSC over UDP on loopback, off by default, addresses generated from the manifest; and shared memory for the clock and levels feed |
| v3 network reliable | The same WebSocket, now reachable on the local network, pairing mandatory; TLS for anything not on a private wired network [assumption; the user's earlier note that the fast stream may stay unencrypted on a trusted network stands, pairing is still required] |
| v3 network fast lossy | UDP: OSC-style small messages for controls, a time-stamped feed for clock and levels (as already specified in V2-063's v3 part) |
| Not chosen | gRPC; a custom binary protocol of our own |

**Why this fits the two-connection rule.** The reliable connection is the WebSocket or pipe: it carries the manifest, the state tree, the commands that must arrive, the acknowledgements and the events that must not be lost. The fast connection is UDP: continuous controls (latest value wins) and the feed of clock and levels (a lost packet is replaced by the next one). A client may use only the first. Phones and web pages can use only the first at first (WebSocket with small latest-value-wins messages, as already noted in IR-165) and add the second if they need it.

**What is v2 and what is v3.**

| Item | Tranche |
|---|---|
| In-process API, manifest, scopes, audit log, gig lock | v2 |
| Named pipe and localhost WebSocket, pairing for local programs | v2 |
| Loopback OSC | v2 |
| Reachable over the network, pairing devices, UDP data feed to other machines, phone surface | v3 (V2-061, V2-063 v3 part, V3-005) |
| Remote MCP over the internet | Not planned (see section 3.6) |

---

## 3. MCP, the Model Context Protocol

### 3.1 What it is today (research, 13 Nov 2026)

Source: modelcontextprotocol.io. The page "Specification, latest" points to revision **2026-07-28** **[confirmed]**. I found no newer dated revision; a "draft" folder also exists on the site, so a newer one may arrive.

| Topic | Finding |
|---|---|
| Shape | JSON-RPC 2.0 messages between a **host** (the AI application), a **client** (its connector) and a **server** (ours). Revision 2026-07-28 is stateless: every request carries its own protocol version and the client's capabilities in a metadata field, and there is no connection-wide session or initial handshake. Older revisions used an `initialize` handshake and sessions; the spec describes how to fall back for older clients. **[confirmed]** |
| Server features | **Tools** (functions the AI model may call), **Resources** (data for context, identified by URI, listable, readable, with URI templates), **Prompts** (templated messages and workflows for the user). A server declares which it supports. **[confirmed for tools and resources; prompts listed on the overview page, prompts page not read]** |
| Client features | **Elicitation**: the server can ask the user for more information. In this revision it is done by returning an "input required" result that the client answers and retries, not by a server-initiated request. **[confirmed]** |
| Notifications | A client opens a long-lived `subscriptions/listen` stream and receives list-changed and resource-updated notifications; progress and log messages flow on the response stream of the request they belong to. **[confirmed]** |
| Transports | **stdio** (the client starts the server as a child process; newline-delimited messages) and **Streamable HTTP** (a single endpoint; each message is a POST; replies are JSON or a per-request event stream). Custom transports are allowed; those over a byte stream such as Unix sockets should reuse the stdio framing. The old HTTP+SSE transport is deprecated. **[confirmed]** |
| HTTP security | Servers must validate the `Origin` header (against DNS-rebinding), should bind only to localhost when local, and should authenticate. **[confirmed]** |
| Authorisation | Optional. For HTTP transports it follows OAuth 2.1 with protected-resource metadata, resource indicators, client ID metadata documents (dynamic client registration is deprecated), scope challenges and step-up. For stdio it says implementations **should not** use that flow and should take credentials from the environment. **[confirmed]** |
| Extensions | **Tasks**: a long operation returns a durable task id; the client polls, can answer mid-way questions and can cancel; statuses working, input_required, completed, failed, cancelled. Also "Skills over MCP" and "MCP Apps" (interactive UI inside the chat). Extensions are opt-in. **[confirmed]** |
| Tool safety text | The spec says tools are arbitrary code execution; hosts must get explicit user consent before invoking a tool; tool annotations (hints about behaviour) must be treated as **untrusted** unless from a trusted server; there should always be a human able to deny a call. Servers must validate inputs, rate-limit and sanitise outputs; clients should confirm sensitive operations, show inputs, time out and log usage. **[confirmed]** |
| Read-only and destructive hints | Earlier revisions defined tool annotation hints such as "read-only" and "destructive". The fetched page confirms annotations exist and are untrusted but I did not see the hint list. **[general knowledge for the names; to verify]** |

**What this means for design.** The newest revision removes sessions, which suits a thin adapter: it holds almost no state. Tasks match our long jobs. Elicitation gives a built-in way to ask "are you sure". But the spec itself says these protections are the host's job and cannot be enforced by the protocol, so **Combine Pro must enforce its own rules in the engine** (section 1.7) and treat the MCP host's consent screen as an extra layer, not the main one.

### 3.2 What an MCP server for Combine Pro would let an assistant do

All examples go through the Combine API; each says which scope it needs and what the safe form is.

| Task a DJ might ask | What the assistant does through the API | Scope | Safe form |
|---|---|---|---|
| **"Get this playlist ready for Saturday."** | Run the set check (V2-078) on the playlist: file present, analysed, grid checked, cues, stems ready, Trellis blocks present, loudness. Report what is missing. Start the missing analysis as background jobs. Suggest grid fixes (V2-036) as proposals. | `observe`, then `library` | Report first (read-only). Analysis jobs are allowed after a yes. Grid changes are drafts the user applies. Never runs while a deck plays (the set check already says so). |
| **"Find tracks that sound like a sunset, mid-tempo, warm."** | Query Crate by tempo range, key, loudness, tags, comments, play history; the assistant does the fuzzy reading of the words. Later, a "similar to this track" query. Create a smart playlist as a draft. | `observe`, `library` for the draft | Read-only unless asked to save. |
| **"Build a set order from this crate by key and energy."** | Read the tracks with key, tempo and loudness (and energy if Crate has it, see open questions), propose an order with the key steps and tempo steps explained, and write it as a new playlist draft. | `observe`, `library` | The result is a new playlist; no existing playlist is changed. |
| **"Why is this track missing?"** | Read the missing-file record: last known path, drive and folder, fingerprint matches elsewhere, whether the drive is mounted, when it last played. Explain in plain words. Offer relink candidates. | `observe` | Read-only. Relinking is a separate, confirmed command. |
| **"Write me a mapping for my controller from this description."** or **"Write a script: every 16 bars open the filter for one bar."** | Read the manifest and the example scripts, write the script package into a **draft** folder, run it against the offline test bench or a recorded input, report the result. | `observe`, `library` (draft only) | The user reads it, enables it in Settings, and sees the scopes it asks for. An assistant can never enable a script. |
| **"Dip the bass for 16 bars at the second drop."** | Read the track's record: grid, cues, the sections. Write a Trellis lane (EQ low move, 16 bars from the marked drop) into a **named overlay version**, not over the user's existing one. Render nothing; the user previews it on a deck. | `library` | A draft version, with a one-line description of what changed and a one-step "discard". The clean version is untouched by design (Trellis never changes the song). |
| **"Run the set check for tonight's gig."** | Same as the first row, ending with the one line: ready, or what is not. | `observe` | Read-only. |
| **"The sound glitched in the second hour. What happened?"** | Read the flight recorder dump (V2-053) and the audit log, the overload counters and the block time budgets; summarise what ran, what overran, what changed just before. | `observe` | Read-only. |
| **"Make export packs for rekordbox and Traktor."** | Start the export pack jobs (V2-077), report what could not be carried. | `library` | Writes only into the export folder the user picks; never touches originals; each pack is disposable. A yes before starting. |
| **"Tidy my tags."** | Read tags and propose a list of changes as a diff. | `library` | Never applied without the user's approval of the diff. Tags are stored in Crate's record, not in the file. |
| **"Explain what this effect or setting does."** | Read the manifest help text and current values. | `observe` | Read-only. |
| **"Remind me what I played last month at that venue."** | Read gig history (V2-022 if built) and play counts. | `observe` | Read-only. |

Things an assistant should **not** be offered, even with permission: playing, mixing or changing live controls during a performance; moving or deleting files; installing modules; changing scopes.

**Resources** (things the assistant can read as context): the manifest and help pages; the current state tree; a playlist's readiness report; a track's record; the log and audit log; the flight recorder dump; example scripts and Trellis templates. **Prompts** (ready workflows the user picks): "gig prep", "build a set order", "explain a missing track", "after-glitch review", "write a script from this description". Prompts keep the assistant on the safe path by naming the steps and the checks.

### 3.3 Risks and rules

| Risk | Rule |
|---|---|
| The assistant touches something during a live performance | **The engine refuses.** In `perform` mode or under gig lock, every write and control command from the MCP client is rejected, and the Assist module also announces "gig lock on, read-only" in its first reply. Even read tools that are heavy (a library scan) are refused or queued, because they cost processor time. **[assumption]** The simplest option is to stop the Assist module entirely under gig lock; recommended for the gig laptop: the module is not installed there. |
| Changes to the library or deletes | Mutating tools do not apply changes: they create a **proposal** (a draft with a diff). The user applies it in Crate's screen (a "two-key" rule: the assistant proposes, the user commits). No delete tool exists for music files. A delete tool for Crate's own records (a playlist, a Trellis version) exists only as "move to a recoverable bin". MCP's elicitation can ask the user to confirm in the chat too, but this is an extra, not a replacement, because a different AI client might not show it. |
| Read-only by default | A new pairing for an assistant gets `observe`. `library` is granted per session by the user, with an expiry. `control` is not offered to assistants in v2. [assumption] |
| Every action logged | The audit log (1.7) records the assistant as the client, with the tool name, parameters and the result. A visible "assistant activity" panel in Crate shows it. One undo group per assistant session. |
| No music file ever modified | The API has no command that writes to a music file; the MCP server therefore cannot. Export packs write copies into a new folder. |
| Prompt injection through the library | Track titles, comments and tags are written by other people and can contain text that looks like instructions to an AI. The adapter returns library text in clearly marked data fields, never as free instructions; the engine's rules do not depend on the assistant behaving well; and no tool turns text found in a tag into a command. Scopes and the proposal rule limit the damage. This is a known class of risk for any tool-using AI and cannot be removed completely, only bounded. |
| Library data leaves the laptop | The assistant is an AI service in the cloud unless the user runs a local model. Titles, tags, folder paths and play history would be sent to the AI provider. The user decides per assistant client and per query. A "privacy" setting can strip file paths and personal fields from results. [assumption] |
| A buggy or malicious second program on the laptop | Pairing tokens, per-client scopes, user-level pipe permissions, Origin checks. |
| Latency | Irrelevant to MCP. It never touches live sound; a reply in a second or three is fine. This means the adapter can be written for clarity, not speed. |
| Cost of extra code in the engine | None on the audio thread. The adapter lives outside the engine process, or on a non-audio thread. |
| MCP spec churn | The adapter is thin and generated mostly from the manifest, so a new spec revision is a small rewrite of one module. |

### 3.4 The adapter is a thin layer, not a second path

| MCP concept | Maps to | Generated from the manifest? |
|---|---|---|
| Tool | One command, or a small group for a task the manifest marks as "assistant-friendly" (for example "check this playlist") | Yes, mostly; a few hand-written task tools |
| Tool input and output schemas | The manifest's parameter and result types | Yes |
| Resource | A state path or a query result (a track record, a playlist report, the log) | Yes |
| Resource subscription | An API event subscription (rate-limited) | Yes |
| Prompt | A hand-written playbook | No (a few files of text) |
| Long task (Tasks extension) | A Combine API job | Yes |
| Elicitation | A confirmation the API demands for `library` commands | Yes |
| Authorisation | Local pipe pairing (stdio use: credentials from the environment, as the spec advises) | n/a |

The adapter adds three things the API does not need on its own: friendlier tool names and help text for an AI, result shaping (shorter, ranked lists), and the prompts. It adds **no** new capability: if a thing cannot be done through the Combine API, it cannot be done through MCP.

### 3.5 Built in, optional module, or separate program?

| Option | For | Against |
|---|---|---|
| Built into the main program, always on | One program | An open door on every laptop including the gig laptop; every user pays for it; more code that must be audited |
| Optional module (a block-style module switched on in Settings) | Fits the module model; off by default; absent on the gig laptop; installable through the Hub | Needs the module system (stage 9), or built in and switched off before then |
| A separate small program | Cleanest separation; can crash without hurting the engine | A second program, against the owner's "one program" preference. The Hub is already the one agreed exception; a second exception should be avoided. |

**Recommendation.** An **optional module, shipped in the same program file**. Concretely: the main executable can be started in a quiet "assist" mode with no window. It connects to the running Combine Pro through the local pipe, and speaks MCP over standard input and output to the AI application that launched it. This is how stdio MCP servers are normally used: the AI client starts the server as a child process **[confirmed]**. That gives:

- one program, one install, one version (so the adapter and the manifest always match);
- off by default; a Settings switch (and later the Hub) controls it; not installed on the gig laptop;
- crash isolation (the adapter is a separate process in practice);
- no extra service running in the background (nothing runs until an AI client starts it, which fits the Hub's "no always-on service" rule).

Until the module system exists (stage 9), it is simply built in and gated by a setting. Streamable HTTP on localhost can be added for AI clients that prefer it, with Origin checks. The Rust side can use an existing MCP library **[general knowledge: an official Rust SDK exists; not checked]**.

### 3.6 What not to do

- Do not offer MCP over the open internet or the venue network. A remote AI controlling a laptop adds the authorisation stack (OAuth 2.1 and more **[confirmed]**) for a case with no clear need. If ever wanted, it is a v3 or later item behind pairing (V3-009 below, kept as "not recommended yet").
- Do not give the assistant `control` scope for live sound in v2. If a "voice or chat DJ helper" is ever wanted, it should go through its own design, with the gig rules reversed on purpose and the owner's decision.

---

## 4. Recommendation

### 4.1 Is it worthwhile?

**The API: yes, and it should be treated as a design rule, not a feature.** Cost is mostly discipline at stage 1 (every action a registered command with a typed description) and small pieces of transport work after. Benefits: scripting, the Console, controller work, test tools, a phone surface and lighting feeds all come from it, and each would otherwise need its own interface.

**MCP: yes, as a small optional module after Crate exists.** It is the cheapest high-value use of the API: the manifest does most of the work. It is not on the critical path and must not shape the core. The best value for a DJ is gig preparation (set check, grid fixes, missing files, set ordering) and writing scripts, mappings and Trellis drafts from plain descriptions. These are all off-air jobs, where the API's rules are easy to keep.

### 4.2 What to build first

1. **Decide the rules now, in writing** (names, versions, scopes, timing, never-exposed list): S.
2. **At stage 1,** build the command registry so each command carries its type, scope, timing class, `gig-safe` and `writes-library` flags, and the engine can print the manifest: M added to stage 1's L.
3. **At stage 2,** put the Console on the local pipe or WebSocket door, with pairing, scopes and the audit log: M. This is the first real test.
4. **After stage 4 (Crate exists),** MCP read-only: M (about 1 week on top of the manifest).
5. **Stages 6 to 9,** MCP write tools as drafts and proposals, Trellis and script drafting, export jobs: M to L.

### 4.3 Where it goes in ROADMAP.md

| Stage | Add | Items below |
|---|---|---|
| 1 backbone | The API rules and the manifest generator, built into the command list | V2-088, V2-089 |
| 2 backbone | Local doors (pipe, WebSocket), pairing, scopes, audit log, engine-enforced gig lock; the Console is the first client | V2-090, V2-091 |
| 4 | Combine Assist, read-only (needs Crate's data and the set check's inputs) | V2-093 |
| 5 | Script bindings generated from the manifest; loopback OSC with the controller work | V2-092 (and V2-087) |
| 6 | Assist write tools as proposals (needs Trellis second wave and Crate shelves) | V2-094 |
| 9 | Assist playbooks, export jobs, module packaging through the Hub | V2-095 |
| 11 (v3) | The network doors, with the engine as a service | V3-008 (with V2-061) |
| later (v3) | A phone surface on the same doors | V3-005 (existing) |

Gate additions: stage 1 "every command the screen sends appears in the manifest (automated check)"; stage 2 "the Console runs as an ordinary client for an hour, and a client without `control` scope cannot move a fader"; stage 4 "the assistant's read-only session produces a correct set check on a 100-track playlist and cannot change anything (tested by trying)".

### 4.4 Effort (guesses, unreviewed by Dev)

| Piece | Size |
|---|---|
| Rules document and manifest design | S |
| Command registry with manifest generation | M |
| Local pipe and WebSocket doors, pairing, scopes, audit log, gig lock enforcement | M to L |
| Generated docs, script type hints, test tools | M |
| Loopback OSC bridge | S to M |
| Combine Assist read-only | M |
| Combine Assist proposals and drafts | M to L |
| Playbooks and packaging | S |
| Network doors (with V2-061) | L |

Rough total new effort outside the stages that already exist: 6 to 9 weeks of work, spread over the roadmap.

### 4.5 Names

| Thing | Proposed name | Notes |
|---|---|---|
| The API | **Combine API** | Fits "Combine Engine", "Combine Kit". Its three parts: commands, state, events. Its generated description: the **API manifest**. |
| The MCP server | **Combine Assist** | Plain and clear. Farm-theme alternative: **Farmhand** (like Harvesta, Crate, Trellis). |
| The assistant's proposals | **Drafts** | A word the user already knows from Trellis versions. |
| The mode that blocks it | **Gig lock** (existing word); engine state "perform" | |

Add to NAMES-v2.md if agreed. "Assist" is a generic word, and no trademark has been checked, as instructed.

---

## 5. Ideas to bring home

Facts marked [confirmed] were read today from the source named; the rest is general knowledge, to verify at spec time.

| Source | What it does well | What to copy |
|---|---|---|
| **REAPER, ReaScript** | Scripts in EEL2, Lua or Python call the whole extension API; the program generates its own up-to-date API documentation from the running build **[confirmed]** | The manifest-as-documentation idea: the documentation is produced by the program, so it cannot be stale. Offer a script language that is easy to start with. REAPER's web remote is a way to control it from a browser **[general knowledge, not checked]**; copy the idea for the phone surface. |
| **OBS Studio, WebSocket API** | One WebSocket; JSON by default or MessagePack on request; a challenge-and-response login so the password is never sent; event subscriptions by category bitmask with high-volume events opt-in; request batches with a choice of execution (in order in real time, in order per frame, parallel); an RPC version that is negotiated **[confirmed]** | Almost all of it: the two encodings; the version negotiation; per-category subscriptions with opt-in for heavy streams; batches (a script or an assistant sending "do these three things together" at one clock time maps to our time-stamped batches). Copy the login idea for pairing. |
| **Home Assistant, API and MCP server** | Exposes devices to an AI through an MCP endpoint; OAuth with PKCE; only entities the user has exposed are reachable through the device tools; the main toolset requires an administrator account by default; a "read-only" option limits tools to those that change nothing; separate URLs for separate toolsets; Claude asks permission before each tool call **[confirmed]** | **Closest model to our case.** Copy: exposure is opt-in and chosen by the user; read-only as a setting; separate tool sets (a "gig prep" set, a "script writing" set) so an assistant only sees the tools its job needs; admin required for dangerous sets. |
| **Ableton Live, Live Object Model and remote scripts** | A tree of objects with properties, functions and change listeners that scripts reach **[general knowledge]**. Community MCP servers exist and reach Live through a remote script over TCP, through OSC, or (one listing says) through an official extensions mechanism **[confirmed that these projects exist; their quality was not checked]** | The "tree of objects with listeners" shape is our state tree plus events. Note the community servers were built around an API not designed for them; ours is designed for it from the start. One listing described a server as "severely underpowered" with a single read-only tool, which is a warning against thin, un-useful tool lists. |
| **Bitwig, controller API** | Controller scripts in JavaScript against a versioned API; a documented host API object **[general knowledge, not checked]** | Versioned API with declared requirements by the script; scripts name the API version they were written for. |
| **Mixxx, control bus and controller scripts** | Hundreds of named controls with a published list; connections; settings pages that scripts declare (MODULES-v2.md, from the Mixxx study) | Already adopted for scripting; this design extends the same names to every door. |
| **REAPER and Ableton community MCP servers** | Several exist with dozens of tools each; one offers "tool profiles" to limit which tools are exposed; a gateway page notes that one has destructive tools (such as deleting a track) with no undo **[confirmed that these listings say so; not verified against the code]** | Tool profiles (exposed sets, as with Home Assistant). And the warning: do not expose destructive tools without undo. We expose none for music files and put everything else behind drafts and an undo group. |
| **DJ software with an MCP server** | My one search found none **[confirmed for that search only; not exhaustive]** | This would be a first in DJ software, which is a point of difference (see the "performance as data" edge in TECH-STRATEGY section 1) but also means no one to copy. |
| **Blender, Python API** | The same API the interface uses is open to scripts, and operations take part in undo **[general knowledge]** | The dogfooding rule and the undo groups. |
| **Figma, plugin API** | Plugins run in a sandbox with a limited, versioned API; there is an official MCP server **[general knowledge; not checked]** | Sandbox plus declared access; a sign that vendors now expect both a plugin API and an MCP face. |
| **Ableton Link and OSC ecosystem** | Open, simple, widely used for time and fast controls **[general knowledge]** | Already chosen for the clock and the fast door. |

---

## 6. Proposed backlog rows

Same table style as BACKLOG-v2.md and BACKLOG-v3.md. IDs follow the last used (V2-087 and V3-007). All status "candidate". Fit uses the file's words (high, good). The numbers are proposals for the planning session to assign or change.

| ID | Item | Source | What / why | Fit | Effort | Depends | Status |
|---|---|---|---|---|---|---|---|
| V2-088 | **Combine API: one contract for commands, state and events** | user, 2026-11-13 ("an API across this tool set"); this design study (reference/research/v2/api-and-mcp-design.md) | The command list (backbone decisions 1 and 4) published as one API with three verbs: do (command), ask (state query), watch (event subscription). One naming scheme (namespace, noun, verb; state as paths), one versioning scheme (API version; per-command since, deprecated, stability; additions only), time-stamped commands (now, at clock time, at beat, next boundary; deadline and late policy), jobs for long work (id, progress events, cancel), rate limits (latest-value-wins for continuous controls, token buckets for the rest), undo groups per client session. Rule: the screen and controllers use the same API in process; an automated check fails if a screen command is not in the manifest. A never-exposed list is part of the contract: audio thread, music-file writes or deletes, free file paths, install and update, pairing. | high | M (on top of the command list) | V2-060 seam 4 | candidate |
| V2-089 | **API manifest: one generated description for docs, scripts, OSC, MCP and tests** | this design study | The engine builds a machine-readable description of the whole API from its own command registry: names, types (JSON Schema), units, ranges, help text, scope, timing class, gig-safe flag, writes-library flag, since and deprecated, rate class, content hash. Generates: reference docs, script type hints for V2-087, the OSC address list, MCP tool and resource lists, test fixtures, the pairing screens' wording, a compatibility report for the Hub. Modules and blocks register into it through the Kit. | high | M | V2-088, V2-070 | candidate |
| V2-090 | **Local doors: named pipe, localhost WebSocket, pairing** | this design study | JSON-RPC 2.0 messages over a Windows named pipe (one message per line) and a WebSocket on 127.0.0.1 with Origin checks; off by default except for the Console; one-time pairing by the user on screen with a per-client token stored with user-only permissions; the Console as the first ordinary client. The same messages the in-process door uses. Optional MessagePack encoding only if measurement asks for it. | high | M to L | V2-088, V2-066 (start) | candidate |
| V2-091 | **API permissions: scopes, gig lock enforced by the engine, audit log** | this design study; owner's "gig lock blocks it" | Four scopes (observe, control, library, admin), per client, default observe, grants that can expire; script manifests declare scopes; engine refuses non-gig-safe commands and all library and admin commands while in perform mode or under gig lock, whichever client sends them; audit log of every change (who, when, what, result, undo group) readable by observe, shown as an "activity" panel; v3 roles map onto scopes. Link the Hub's gig lock and the engine's performance mode (to confirm). | high | M | V2-088, V2-072 (gig lock) | candidate |
| V2-092 | **Loopback OSC and generated bindings** | this design study; V2-063 | OSC over UDP on 127.0.0.1 for fast controls (latest value wins) and the clock and levels feed, addresses generated from the manifest; script bindings and type hints generated for V2-087; the first controller-surface test (Open Stage Control is the first to try, from IR-165). Off by default. | good | S to M | V2-089, V2-087 | candidate |
| V2-093 | **Combine Assist: an MCP server, read-only first** | user, 2026-11-13 ("an MCP server for added flexibility and interactivity"); this design study | An optional module in the same program, started in a quiet mode with no window, speaking MCP (spec revision 2026-07-28: tools, resources, prompts; stdio, optional localhost HTTP) to an AI application and the Combine API over the local pipe. Read-only tools: set check (V2-078), missing-file explanation, find tracks by description and tags, tempo, key and loudness queries, logs, flight recorder, audit log, manifest help. Generated from the manifest. Off by default; not installed on the gig laptop; engine refuses it under gig lock. A thin adapter: no capability the API does not have. | high | M | V2-089, V2-090, V2-091, V2-074, V2-078 | candidate |
| V2-094 | **Combine Assist: proposals and drafts** | this design study | Write tools never apply changes. They create drafts with a diff: smart playlists and set orders, grid-fix proposals, tag tidy-ups, scripts and mappings (in a draft folder, run against the test bench), Trellis lanes in a named overlay version, export pack jobs into a chosen folder. The user commits in Crate's screen. Long jobs use the Tasks shape. No delete tool for music files; Crate-record deletes go to a recoverable bin. One undo group per assistant session. Privacy setting to strip paths and personal fields from results. | high | M to L | V2-093, V2-076 (second wave), V2-087, V2-077 | candidate |
| V2-095 | **Combine Assist playbooks and packaging** | this design study | A handful of prompts the user can pick: gig prep, build a set order, explain a missing track, after-glitch review, write a script from a description. Tool profiles (small sets exposed per job, as Home Assistant does). Packaged as a module in the Hub. A test that tries to break the rules (assistant tries to write during a gig lock, to delete, to enable a script) and must fail every time. | good | S to M | V2-094, V2-071, V2-072 | candidate |
| V3-008 | **Combine API over the network** | this design study; V2-061 | The same API, reachable over the local network: WebSocket for the reliable side, UDP (OSC-style controls and the time-stamped clock and levels feed) for the fast lossy side, pairing mandatory for every device, TLS outside a private wired network (to confirm), clocks aligned by Combine Link, roles mapped to scopes. Adds no new commands. | high | L (with V2-061) | V2-061, V2-063 (v3 part), V2-090, V2-091 | candidate |
| V3-009 | **Remote MCP over the internet** | this design study | Not recommended yet. MCP over HTTP with OAuth 2.1 so an AI service could reach a laptop from outside the venue network. Large security surface and no clear need. Listed only so the question has an answer. Revisit only if the owner asks. | low | L | V3-008, V2-093 | candidate (not recommended) |

---

## 7. Open questions and risks

### Questions for the owner

1. **Is one "gig lock" the right switch for everything?** This design makes the engine's performance mode and the Hub's gig lock work together so one switch blocks assistants, scripts that write, and updates. Is that what you want, or should the assistant be blocked separately from updates?
2. **How much should an assistant be allowed to change without a click?** The design says never in the library: only drafts you commit. A looser setting ("let it apply tag changes on its own") is possible but needs your decision.
3. **Is it acceptable that library details (titles, tags, paths) are sent to an AI service when you use the assistant?** If not, the choices are a local model, or a privacy setting that strips fields. Do you want that setting from the first version?
4. **Do you want a phone or other program to be able to send commands in v2, or observe only?** The design offers local control for trusted programs, off by default.
5. **Names:** Combine API and Combine Assist (or Farmhand)? Add them to NAMES-v2.md?
6. **Should an assistant ever be allowed to press live controls** (a chat or voice DJ helper)? The design says no for v2.

### Questions for Dev

1. Can the command registry carry the extra fields (scope, timing class, flags, types) without cost on the audio path? (Believed yes: they are only read at registration and by the non-audio doors.)
2. Windows named-pipe access control and WebSocket on loopback: which libraries, and any known trouble with Windows Defender prompts or firewalls on a gig laptop? (The Hub's M4 test is related.)
3. Message volume: can the state feed (positions, meters) be served at a useful rate through JSON without strain on a low-spec laptop (the Yoga is the reference)? If not, use MessagePack or the shared-memory feed for those only.
4. Is "energy" a field Crate will hold? The set-order example depends on it; without it the assistant can only use tempo, key, loudness and tags.
5. How are Trellis drafts stored (a separate version flag in the record)? The design assumes a draft is just a named, unpublished version.
6. Does the MCP library choice (and the quiet start mode of the main program) work with the one-binary plan and with how AI applications launch servers on Windows?

### Risks

| Risk | Comment |
|---|---|
| The API grows by accident and is not the screen's API | The dogfooding rule and automated check are the control. If it is skipped, the API becomes a second path, which breaks the backbone. |
| The manifest is a lot of up-front typing for every command | Mitigate by deriving types from the Rust command definitions with macros or generators rather than writing them by hand [assumption]. |
| An open local door is attacked or misused | Off by default, pairing, per-client scopes, Origin checks, loopback only in v2. |
| Prompt injection through track metadata | Cannot be eliminated; bounded by drafts, scopes, no delete, and gig lock. |
| MCP standard changes (the 2026-07-28 revision already removed sessions and the standalone stream) | Thin adapter generated from the manifest. Pin the version supported and say so. |
| Scope creep: "AI that mixes for me" | Written out as a non-goal for v2. |
| The assistant produces bad grids or order and the user trusts it | Everything is a draft with a diff, shown in Crate; set check and grid checks stay deterministic code, not AI judgement. |
| Timing: an API door loading the engine during a gig | Engine-enforced gig lock; rate limits; library work in the background; the Assist module absent on the gig laptop. |
| Licensing and public release (2 years away) | An API that exposes a private product's internals needs a review before going public: names, which commands are public, and the Kit's rules. Add to TECH-STRATEGY section 7 when the API exists. |
| This design is from desk research | No code was read for this study beyond the planning documents; Dev's review of the command list and the existing message boundary may change sizes and order. |

---

## Sources

Accessed 2026-11-13 and read today (facts marked **[confirmed]** above):

- Model Context Protocol, Specification (latest = revision 2026-07-28): https://modelcontextprotocol.io/specification/latest
- MCP, Authorization: https://modelcontextprotocol.io/specification/latest/basic/authorization
- MCP, Transports overview: https://modelcontextprotocol.io/specification/latest/basic/transports
- MCP, Streamable HTTP transport: https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http.md
- MCP, Tools: https://modelcontextprotocol.io/specification/latest/server/tools
- MCP, Resources: https://modelcontextprotocol.io/specification/2026-07-28/server/resources.md
- MCP, Tasks extension overview: https://modelcontextprotocol.io/extensions/tasks/overview.md
- OBS Studio, obs-websocket protocol (the first 100,000 characters of about 166,000 read): https://raw.githubusercontent.com/obsproject/obs-websocket/master/docs/generated/protocol.md
- Home Assistant, MCP Server integration: https://www.home-assistant.io/integrations/mcp_server/
- REAPER, ReaScript: https://www.reaper.fm/sdk/reascript/reascript.php
- Web search, Ableton Live and REAPER MCP servers (listings only, not the code; for example https://glama.ai/mcp/servers/qk0rlpmzec, https://pypi.org/project/reaper-mcp-server, https://glama.ai/mcp/servers/shiehn/total-reaper-mcp, https://policylayer.com/policies/shiehn-total-reaper-mcp, https://mcp.directory/blog/ableton-mcp-complete-guide-2026)

Project documents read: NAMES-v2.md, ARCHITECTURE-overview.md, TECH-STRATEGY.md, ROADMAP.md, MODULES-v2.md (Scripting, master controls, the SDK, the manager), ARCHITECTURE-platform.md sections 9 and 11, BACKLOG-v2.md and BACKLOG-v3.md (V2-060, V2-061, V2-063, V2-070, V2-076, V2-077, V2-087, V3-005).

Not read today, so any statement about them is **[general knowledge]**: the MCP prompts page and the tool-annotation hint list; the JSON-RPC 2.0 specification (jsonrpc.org); the OSC specification; gRPC and gRPC-Web documentation; OpenRPC; the Bitwig controller API; Ableton's Live Object Model; Blender's Python API; Figma's plugin API and MCP server; the Rust MCP SDK; the remaining 66,000 characters of the OBS protocol page.
