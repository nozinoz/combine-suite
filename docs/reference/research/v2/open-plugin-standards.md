# Open plugin standards as the core-to-module contract

Research date: 2026-11-13. Method: web search and page fetches. Facts and ideas only, no code copied.
Marking: "(unverified)" means I could not confirm it from a primary source (the standard's own repo/docs, the vendor's own page). Forum posts and press articles count as unverified unless stated.

## 1. Summary (10 lines)

1. Recommendation: make CLAP the binary contract between the core and its modules (effects, instruments, sampler, drum machine).
2. CLAP is MIT, has a pure C ABI, and lives in the free-audio GitHub organisation (started by u-he and Bitwig; no formal governance document found, see validation pass). Its header set is the right shape for a "core plus downloaded modules" design.
3. CLAP already carries what a mixer needs: audio ports, parameters with per-note modulation, note events, tempo/beat/bar transport, state, GUI embedding, thread pools.
4. Windows GUI works: the host gives the plugin a parent HWND (`clap.gui` with the `win32` window API). A module can bring its own designed screen and the host shows it inside its window.
5. CLAP extensions are plain string IDs plus a struct of C function pointers, so private extensions (host clock, library access, "deck" role) are a supported pattern. The CLAP project itself says vendors may ship proprietary extensions.
6. VST3 SDK is now MIT: confirmed from Steinberg's own docs (since SDK 3.8, released 2025-10-20/21). GPLv3 and the old proprietary licence are no longer offered. So VST3 hosting is legally easy now.
7. VST3 is still the format Ableton, Native Instruments and most commercial vendors ship. It is C++ COM-style, heavier. Treat it as an optional second adapter later (host side), not the core contract.
8. LV2, AU, AAX are poor fits for Windows. ARA 2 is an add-on to other formats, not a base. WAM is browser-only.
9. Ableton, NI, rekordbox and Serato do NOT host or expose CLAP, and none exposes a way for their products to plug into our core. Shared timing via Ableton Link (dual GPLv2+/proprietary) and MIDI clock is the realistic bridge.
10. Rust: `clack-host`/`clack-plugin` (MIT/Apache-2.0) and `clap-sys` (MIT/Apache-2.0) exist and cover hosting, but clack says breaking API changes can still happen. Budget time to own a thin layer yourself. (Validation: clack-host is published on crates.io as 0.2.0, updated 2026-09-12; clap-sys is 0.5.0, Jan 2025. The recommendation stands.)

## 2. Comparison table

| Standard | Governance | Licence | Windows | ABI / language | Covers | Ecosystem | Rust | Main weakness |
|---|---|---|---|---|---|---|---|---|
| CLAP 1.x | free-audio community; origin u-he + Bitwig | MIT | Yes (win32 GUI) | C ABI, stable 1.x | Audio ports, params, notes, events, transport, state, GUI, threads, presets, extensions | Hosts: Bitwig, Reaper, FL Studio, Studio One + small hosts. Surge XT, u-he, FabFilter, TAL, Vital (vendor listed) | clack (host+plugin), clap-sys, nih-plug (plugin only) | Few big-vendor plugins; thin maintainer base; many extensions still draft |
| VST3 (3.8+) | Steinberg | MIT (since 3.8, Oct 2025) | Yes | C++ COM-like interfaces | Processor/controller split, params, events, note expression, process context, GUI (IPlugView), state | Biggest ecosystem; Ableton, NI, nearly all commercial | vst3 crate (MIT/Apache) generates raw bindings from headers; needs libclang | Heavy C++ API; hosting is more work; was GPL/proprietary until late 2025 |
| LV2 | Open community (Harris, Robillard) | ISC | Weak (Linux-first; unverified on Windows) | C headers + RDF/Turtle metadata | Core + extensions, UI, state, worker | 1200+ plugins; Ardour, Carla, Mixxx, Qtractor | rust-lv2: plugins only, no hosting | Windows support thin; metadata files; unclear Windows hosts |
| Audio Units v2/v3 | Apple | Apple SDK (AudioUnitSDK Apache 2.0) | No (Apple platforms) | C++/ObjC/Swift | Full plugin model | Logic, GarageBand | n/a | Not on Windows |
| AAX | Avid | Click-through licence; GPL3 or Avid licence (per clap-wrapper note) | Yes, Pro Tools only | C++ | Pro Tools, VENUE S6L, Media Composer plugins | Pro Tools users | none found | Signing via iLok and PACE; closed |
| ARA 2 | Celemony | Apache 2.0 | Via host format | Extension to VST3/AU/AAX/CLAP | Plugin reads audio from host on demand; tempo/key exchange | Melodyne, DAWs | none found | Not a standalone format |
| Web Audio Modules 2 | Community (Kleimola, Larkin) | Per-plugin | Browser | JavaScript/WASM | Audio, MIDI, OSC, parameters | 40+ community plugins | n/a | Browser only |
| NKS (NI) | Native Instruments | Proprietary (partner SDK) | Via VST in NI hosts | Layer on VST/Kontakt | Browsing, preset, param mapping for NI hardware | NI hosts only | none | Closed; not a contract for us |

## 3. Question 1: Which standards exist and which fits best

### 3.1 CLAP
- Governance: started by u-he and Bitwig; repo is free-audio/clap on GitHub. u-he and Bitwig said in 2022 a transparent governance process would follow. I found no written governance model anywhere (repo page, Contributors.md, cleveraudio.org). The LICENSE file names one copyright holder (Alexandre Bique, 2021). Contributors.md lists 18 people from Bitwig, u-he, Cockos, Surge, Ardour, MultitrackStudio, yabridge, MIP2 and others, with no roles. Releases continue: tags 1.2.6 (Mar 2025), 1.2.7 (Nov 2025), 1.2.8 (May 2026), 1.2.9 (Jun 2026), 1.2.10 (13 Jul 2026). So: active, multi-company contributors, but informal governance. (The librearts "mostly one author" remark is secondary and not re-checked.)
- Licence: MIT (repo licence file; u-he page). No fees, no membership.
- ABI: stable 1.x, C only. A plugin built for one 1.x version loads in any 1.x host. All strings UTF-8.
- Stable extensions (from the repo README): state, state-context, params, note-ports, audio-ports, surround, ambisonic, configurable-audio-ports, audio-ports-config, audio-ports-activation, render, latency, tail, gui, voice-info, track-info, thread-check, thread-pool, log, timer-support, posix-fd-support, remote-controls, preset-discovery, preset-load, param-indication, note-name, context-menu.
- Draft extensions (CORRECTED, listing of include/clap/ext/draft, 2026-11-13, 18 headers): background-activation, background-progress, background-state-context, extensible-audio-ports, flush-events, gain-adjustment-metering, mini-curve-display, octave-number, param-hovered, params-origin, project-location, resource-directory, scratch-memory, transport-control, triggers, tuning, undo, webview. The earlier list of six was incomplete. Also event-registry is a stable header (it was missing from the stable list above). All the stable names above match the ext folder.
- Events: note on/off/choke/end, note expression, param value/mod, gesture begin/end, transport, raw MIDI/SysEx/MIDI2. One event queue per block. Event header has a "space ID" (core space = 0). CORRECTED: the stable event-registry header has only a query call: the plugin asks the host for the numeric id of a named space; an unknown name returns false and UINT16_MAX. There is no register call in that header. The host decides which spaces exist. Since our core is the host, it can define its own spaces, but a third-party host cannot be made to.
- Transport event fields: tempo (BPM) with per-sample increment, beat position, seconds position, loop bounds, bar start and bar number, time signature, flags for playing/recording/looping.
- Parameters: stable IDs, modulation amounts, per-note/key/channel/port automation and modulation flags, gesture events, rescan flags.
- Threading: main thread vs audio thread rules are written into the extension headers; thread-pool extension lets a host share worker threads with plugins; thread-check lets plugins verify.
- Ecosystem (as of Nov 2024, cleveraudio.org list): 13 hosts, 68 plugin vendors. Hosts listed: Anklang, Bitwig Studio, Carla, Cockos Reaper, EXT64, FL Studio, Metro, MultitrackStudio, MuLab, Plogue Bidule, Studio One, Qtractor, Zrythm. Vendors include u-he, FabFilter, TAL, Surge Synth Team, Vital Audio, Airwindows, DISTRHO, Linux Studio Plugins, Audio Damage, AudioThing, Plogue, VCV. clapdb.tech tracks newer entries (newest seen dated 2026-09-02).
- Surge XT ships CLAP: confirmed on the Surge project's own site (Windows: VST3 and CLAP; macOS: VST3, AU, CLAP; Linux: VST3, CLAP, LV2; release 1.3.4; licence GPL-3.0). Dexed ships CLAP: confirmed by Dexed's own repo changelog (CLAP support from 0.9.7; GPL-3.0; the page does not list the formats built per platform). Vital: cleveraudio.org lists "Vital Audio" as a vendor; vital.audio lists no formats; KVR/vendor-forum threads and a Sweetwater list point to a public CLAP build since late 2022, with reported gaps (no note expression). Still no primary confirmation. Drum machines: no confirmed CLAP drum machine; clapdb shows a title "Mininn Drum" under Instruments, but I could not confirm it is a drum machine or a CLAP.
- Frameworks: iPlug2, DPF, NIH-plug, CPLUG support CLAP; JUCE only through a community extension (2024 article). clap-wrapper (MIT) wraps a CLAP plugin as VST3, AUv2, AUv3, AAX or standalone; it goes CLAP to other formats, not the reverse.
- Weaknesses: market inertia; few big commercial vendors (no NI, Waves, Xfer as of the 2024 article); thin contributor base; preset-discovery has few host UIs; many valuable features are still draft. A Studio One 7 user comment called its CLAP support half-baked (forum, unverified).

### 3.2 VST3 and the licence question (confirmed)
- Steinberg's VST3 developer portal licence page says VST 3 is licensed under the MIT licence since version 3.8, and states that GPLv3 and the Steinberg proprietary licence are no longer available. Primary source.
- Steinberg's forum release post says "VST SDK 3.8.0 released 2025-10-21" (changelog date 2025-10-20) and "VST 3 is now open source, released under the MIT license". Primary source.
- The press release PDF is dated 2025-10-29 in its URL and 2025-10-15 in its title text; I could not read it (compressed PDF). Date conflict noted. The relicensing itself is confirmed by two primary pages, so the "reports" are true.
- Steinberg's trademark rules still apply to the "VST" name and logo.
- clap-wrapper's README also lists the VST3 SDK as MIT (corroboration, secondary).
- Note: the old status was dual GPLv3 / proprietary. So the new licence matters mainly for non-GPL projects. For this private GPL-OK project it was already usable; the real cost of VST3 is API weight, not licence.
- What it standardises: processor and edit controller as separate parts (can be distributed), bus routing, parameters via IParameterChanges, events, ProcessContext per block, state, units, messages between parts, GUI via IPlugView.
- ABI: C++ COM-like interfaces. Validated: Steinberg publishes a separate C API header repo (steinbergmedia/vst3_c_api), generated from the C++ API. Its LICENSE.txt is BSD 3-Clause (2025), though its README still says "same dual license" (looks stale). So a C-level VST3 host is possible.
- Windows packaging: a `.vst3` folder bundle with the DLL inside, per-architecture folders (x86_64-win, arm64-win, etc.).
- 3.8 added MIDI 2.0 interfaces (IMidiMapping2, IMidiLearn2) and Wayland preview.
- Rust: `vst3` crate (coupler-rs), MIT OR Apache-2.0, v0.3.0 seen (Dec 2025); raw unsafe bindings generated from the C++ headers, needs the SDK downloaded and libclang 6+; I did not confirm it supports writing a host well (unverified). `nih-plug` VST3 bindings are GPLv3 and the framework says it is in maintenance mode (README).

### 3.3 LV2
- Governance: open community, no formal body described on pages I read. Licence ISC (Wikipedia infobox). Spec site says "permissively licensed".
- Model: simple core plus extensions; UI, state, worker are extensions.
- Ecosystem: 1200+ plugins; hosts Ardour, Carla, Qtractor, Mixxx, Mixbus, MusE and others (Wikipedia). Mixxx hosting LV2 matters because Mixxx is a DJ app. Validation caveat: a 2018 DJ TechTools piece on Mixxx 2.2 beta says LV2 was enabled on Linux and macOS but not Windows, with no way to show plugin GUIs. Current Mixxx status unverified. lv2plug.in itself says "permissively licensed" and "all major platforms" and names neither the licence nor Windows; current release 1.18.10.
- Rust: rust-lv2 is dual Apache/MIT, says "work in progress", plugins only, "hosting plugins is not supported".
- Weakness for us: Windows adoption and Windows UI hosting unverified; metadata in separate Turtle files; weaker per-note modulation than CLAP (Ardour's lead agrees CLAP adds mostly modulation, secondary source).

### 3.4 Audio Units (AUv2/AUv3)
- Apple only (macOS/iOS). No Windows. AUv3 loads out of process by default; AUv2 in process (Apple docs via search summary). Not usable on Windows. AudioUnitSDK is Apache 2.0 (per clap-wrapper README).

### 3.5 AAX
- Avid. Hosts: Pro Tools, VENUE | S6L, Media Composer. SDK access needs a click-through licence; commercial release needs a licence from Avid and iLok-based signing (Avid developer page). Not open. Not suitable.

### 3.6 ARA 2
- Celemony, Apache 2.0 SDK. It is an extension to VST3, AU, AAX and CLAP so a plugin can read host audio on demand. Useful later for a sample-editing or pitch module, not a base contract.

### 3.7 Web Audio Modules (WAM 2)
- Browser plugins ("VSTs for the web"), 2.0 released 2021, 40+ community plugins. No fixed licence. Irrelevant to a Windows Rust engine unless a WebView module is wanted.

### 3.8 Newer or other
- I found no new open plugin standard that challenges CLAP (searches 2025-2026). Frameworks (Cmajor, FAUST, JUCE 8) are not standards; Cmajor and FAUST can compile to formats (details unverified).
- CLAP-adjacent: `.wclap` (WebAssembly build of a CLAP via clap-wrapper, per its README) and the draft `clap.webview` extension.
- NKS (NI): a layer on VST for browsing and mapping in NI hosts. Closed.

### 3.9 Verdict for Q1
CLAP, because: C ABI (easy from Rust, stable across separately built core and modules), MIT, built-in per-voice modulation, transport event, small and readable, extension mechanism designed for host-specific features, and the Windows GUI path is simple. Ship VST3 hosting as a later optional adapter if we want NI/commercial plugins; the MIT licence removes the legal worry.

## 4. Question 2: GUI across the boundary

### 4.1 CLAP `clap.gui`
- Window APIs defined: win32, cocoa, uikit, x11, wayland. For win32 sizes are in physical pixels and embedding uses the Win32 SetParent approach. Wayland cannot embed (floating only).
- Two modes:
  - Embedded: host creates a window, calls `create()`, `set_scale()`, size queries, then `set_parent(window)` with the host HWND, then `show()`.
  - Floating: plugin makes its own top-level window; host calls `set_transient()` so it stays above the host window and `suggest_title()`.
- Host must implement (`clap_host_gui_t`): `resize_hints_changed`, `request_resize`, `request_show`, `request_hide`, `closed`. All are marked thread-safe except as noted; GUI calls on the plugin side are main-thread only.
- Plugin side the host calls: `is_api_supported`, `create`, `destroy`, `set_scale`, `get_size`, `can_resize`, `get_resize_hints`, `adjust_size`, `set_size`, `set_parent`, `set_transient`, `suggest_title`, `show`, `hide`.
- Timer and fd support (`timer-support`, `posix-fd-support`) let a plugin run its UI loop on the host's main thread.
- Draft `clap.webview` exists (listed in the README); I did not read it, so a web-based module screen via this route is unverified.
- Answer: yes, a module can bring its own designed screen, drawn by itself (any toolkit it likes), shown inside a host window as a child HWND. The host must provide a top-level or child window, give the plugin its HWND, handle resize requests, keep DPI scale right, forward focus/keyboard correctly, and run the main thread loop.
- Open design point (mine, not from sources): a whole "module screen" bigger than a single plugin panel (deck screen, library screen) would use the same `gui` extension plus a private role extension, so the host knows to give it the main area instead of a rack slot.

### 4.2 VST3
- `IPlugView::attached(parent, platformType)`; platform types: HWND (Windows), NSView (macOS), X11EmbedWindowID (Linux). Host calls `isPlatformTypeSupported` first. Plugin creates its own child window in `attached`; must remove it in `removed`; physical pixels on Windows. Resize: host-driven via `checkSizeConstraint`/`onSize`; plugin-driven via `IPlugFrame::resizeView`. Host passes key events to the view (plugin must not hook keyboards). Threading model not specified on the page I read.
- Equivalent capability to CLAP. Slightly older design, expressed in C++ interfaces.

### 4.3 LV2, AU, AAX
- LV2: UI is an extension with several UI types; the page I could fetch did not describe it (my fetch failed) so details unverified.
- AU, AAX: not relevant on Windows.

## 5. Question 3: Can our own module format be CLAP plus private extensions?

### 5.1 How CLAP extensions work
- A plugin exposes `get_extension(id)` returning a pointer to a struct of C function pointers or null. The host does the same toward the plugin: `host->get_extension(id)`. Both may be called during or after `init`. Pointers stay valid until `destroy`.
- Naming (validated): the CLAP README says you can create and share your own extensions, and each extension identifier should be unique and carry a version in case the ABI breaks. plugin.h sets no format for ids and no prefix rule. Official ids look like `clap.thread-pool` (the `/rev` suffix was not seen in what I read). u-he and Bitwig both say companies may offer proprietary extensions. A reverse-domain prefix is a sensible choice of ours, not a rule.
- Example of a host-specific extension in the wild: `cockos.reaper_extension` gives plugins access to REAPER's own API. Source: REAPER 6.71 release notes as quoted by a search summary (secondary). I did not see it in the CLAP README. I found no Bitwig-specific example (unverified).
- Mechanisms that need no new extension: events carry a space ID. Corrected: a plugin can only ask the host for a space id by name (event-registry); it cannot create one. Useful only where we control the host.
- Custom feature strings: plugin.h calls `features` an "arbitrary list of keywords", null-terminated. So a custom string such as `x-deck` is allowed by the header; no prefix rule exists. Standard names are in plugin-features.h (not read).
- Draft extensions are not frozen; track-info's draft ID is kept for compatibility and "may be removed in 2026" (header text), a sign that drafts do move.

### 5.2 Examples of "native format is CLAP"
- I did not find a host or product whose only native module format is CLAP plus private extensions (searches returned none). Closest: Reaper's REAPER extension on CLAP; Bitwig and u-he as co-authors using it as a main format. clack's README says to its author's knowledge no higher-level Rust CLAP host is yet functional. So we would be early. Mark: "no precedent found" (unverified that none exists).

### 5.3 Mapping our needs to CLAP

| Need | What CLAP gives | Gap / approach |
|---|---|---|
| Host-provided musical clock shared by all modules | `clap_event_transport` each block: tempo, beats, bars, time signature, play/loop flags; draft `transport-control` lets a plugin ask the host to start/stop/set tempo/loop | Standard already covers read side. Master clock stays in the core and is written into every module's transport event. For richer things (phase, quantise, Link peers) add a private extension, e.g. `vendor.clock/1` |
| Access to a track library | Nothing (CLAP has only preset-discovery, resource-directory draft) | Private extension with a small C API: query tracks, request analysis, load file. Keep it read-mostly and main-thread; never call from the audio thread |
| "Deck" role | `track-info` gives return/bus/master flags (track names, colours); nothing for deck | Private extension plus a role advertised in the plugin's feature list. CLAP plugin descriptors have a `features` string list (extra strings possible; details not re-verified), so a custom feature such as `x-deck` is the likely route |
| Whole module screens | `gui` embedding + `webview` draft | Private "screen" role; host decides placement |
| Insert slots and mixer | audio-ports, latency, tail, configurable-audio-ports | Core owns routing |
| Per-voice modulation, sampler/drum | voice-info, note-name, per-note param modulation | Standard |
| State/preset | state, preset-discovery, preset-load | Standard |

### 5.4 Risks
- Private extensions break interoperability only in the sense that third-party plugins simply won't see them: they ignore them. Fine, because they are optional. Plain third-party CLAP plugins would still load as effects/instruments.
- Keep a version suffix in every private ID; keep the structs append-only.
- Keep private extensions in one repo and under MIT, so modules built later in a different tree can use them.

## 6. Question 4: Who adopted CLAP, and what DJ/production apps expose

### 6.1 CLAP adopters
- Bitwig Studio (co-creator; CLAP from v1.0 per librearts; Bitwig's own page names it co-initiator), u-he (co-creator, ships CLAP), Reaper (CLAP since REAPER 6.71, 28 Nov 2022 per KVR/Wikipedia, secondary; Cockos' own changelog not located; plus its own `cockos.reaper_extension`).
- Newer, from the validation pass: Fender Studio Pro (the renamed Studio One, per a secondary source) lists CLAP in a retailer spec and has a CLAP fix in its 8.1 notes (forum copy). Ableton Live 13 (public beta announced Nov 2026, release early 2027 per press) adds ARA 2; I found no CLAP in what was available.
- FL Studio: CLAP added in FL Studio 2024 (announced 2024-07-03; first appeared in beta in March 2024). Image-Line manual lists CLAP among Windows plugin standards. Reported: when a plugin exists in both VST3 and CLAP it may load as VST3 by default (forum, unverified).
- Studio One: CLAP in Studio One 7.0.0 (Oct 2024) per a KVR copy of the release notes (secondary, unverified); Studio One is now sold under Fender (unverified detail).
- Smaller hosts: Anklang, MultitrackStudio, MuLab, Plogue Bidule, Qtractor, energyXT, Zrythm via Carla; some listings conflict on Carla (unverified).
- Plugin makers: u-he, FabFilter, TAL, Surge Synth Team (Surge XT), AudioThing, Vital Audio (listed), DISTRHO, Linux Studio Plugins.
- Ableton: I found no official statement on CLAP. Live's formats on Windows are VST2 and VST3 (Ableton help article, via search summary). Forum users request CLAP; one vague claim of future support is unsourced (unverified).
- Native Instruments: no official CLAP statement found. NI hosts VST3 in Komplete Kontrol and Maschine (NI community posts). A 2026 report that InMusic bought NI is unverified.
- Others (Avid, Steinberg) not adopters.

### 6.2 What the DJ/production apps expose

| App | Plugins hosted | Sync / control | Integration for us | Source quality |
|---|---|---|---|---|
| Ableton Live 12 | VST2, VST3 on Windows (AU on macOS); no CLAP found | Ableton Link (native); MIDI clock out; Max for Live (Suite); Live Object Model; remote scripts in Python (unofficial, undocumented by Ableton); OSC via third-party AbletonOSC | Link peer for tempo/phase; MIDI clock; control surface scripts. Live's built-in devices cannot be loaded into our core | Mixed; Link page is primary, LOM/remote-scripts notes are community (unverified) |
| Traktor Pro 4 | None: forum consensus that Traktor does not host VST/CLAP even on master (unverified, not in the manual pages I read) | Ableton Link and MIDI clock (manual); Link overrides incoming MIDI clock but Traktor can still send MIDI clock; generic MIDI devices via Controller Manager; send-FX to an external mixer | Link or MIDI clock to sync our core; our core can be a send/return effects box via audio routing | Manual primary |
| rekordbox 7 | No VST/CLAP hosting found (not documented either way, unverified) | Ableton Link in performance mode, with listed limits (e.g. hardware controller disables the tempo slider for Link BPM; DVS REL/ABS prevents Link sync) | Link peer. A community tool says rekordbox can only receive Link, not extract it (unverified) | FAQ primary |
| Serato DJ Pro | No arbitrary third-party VST FX in DJ Pro per a user post (unverified); Serato's own FX are built in. Official article on third-party plugins as FX is about Serato Studio (could not fetch, 403) | Link support was added around 1.9.3 (secondary, old); MIDI clock output limited to certain hardware (secondary, old) | Link or MIDI. Treat as unverified | Weak, old |
| Maschine / Komplete Kontrol | Host VST3 plugins; NKS adds preset browsing and parameter mapping | NKS (proprietary, partner SDK); no CLAP | NI instruments only via VST3 in a VST3 host; NKS not usable as our contract | NI blogs, secondary |

### 6.3 What is and isn't possible (plain)
- Possible: sync tempo and phase with Ableton Live, Traktor and rekordbox through Ableton Link. Link is dual GPLv2+/proprietary, header-only C++17; no C API or Rust bindings mentioned on its README. A GPL build is fine for private use (your note). The README also mentions "Link Audio" (sharing audio channels on the shared timeline), which is new and interesting but unexamined (unverified).
- Possible: MIDI clock out of Traktor and Ableton, to drive our core's clock.
- Possible: remote-control Live with OSC/Python scripts (community, fragile).
- Not possible: run an Ableton, Traktor, rekordbox or Serato device inside our core. None exposes its devices as plugins.
- Not possible (as far as found): load our CLAP modules inside Traktor, Serato or rekordbox. They don't host third-party plugins.
- Possible only if the vendor ships it: NI, Ableton and others' third-party plugins (Kontakt etc.) via VST3 if we add VST3 hosting. NI ships VST3 (NI community posts say all NI VST3 plugins work in Komplete Kontrol and Maschine); whether they would load in a custom host is unverified.
- Not possible to expect: Ableton or NI will adopt CLAP soon. No statements.

## 7. Rust crate notes

| Crate | Role | Licence | Maturity (as seen) |
|---|---|---|---|
| clack-host / clack-plugin / clack-extensions | CLAP host and plugin in Rust, on clap-sys | MIT or Apache-2.0 | README: "feature-complete" but breaking changes possible; 376 commits; GitHub Releases section empty, BUT crates.io shows clack-host 0.2.0, updated 2026-09-12, about 62,000 downloads (validated); includes a CPAL host example; says all standard and stable extensions are in clack-extensions |
| clap-sys (glowcoil) | Raw Rust FFI bindings for CLAP | MIT / Apache-2.0 | 118 commits; GitHub shows no releases, BUT crates.io shows 0.5.0 (Jan 2025), about 355,000 downloads. Not updated for the 2025-2026 CLAP 1.2.7-1.2.10 tags as far as the date shows (not checked what changed) |
| nih-plug | Plugin framework (CLAP, VST3), no host | ISC (framework); VST3 bindings GPLv3 | "Maintenance mode" per README; community fork on Codeberg |
| vst3 (coupler-rs) | Raw VST3 bindings | MIT OR Apache-2.0 | v0.3.0 (Dec 2025); needs SDK + libclang |
| vst3-sys | Older VST3 bindings | not checked | not checked (unverified) |
| rust-lv2 | LV2 plugins | MIT / Apache-2.0 | WIP, no hosting; Tier-1 test dates 2020 |
| clap-clap, truce-rack-clap | other CLAP wrappers seen in search | not checked | not checked |

## 8. What I could not verify

(Original list. See section 10 for what the validation pass settled and what is still open.)

- Whether FL Studio 2024's CLAP support and Studio One 7's CLAP support are still current; Studio One detail comes from a forum copy of release notes.
- Vital's CLAP build; Dexed's CLAP build (only a secondary listing); any CLAP drum machine.
- That no host/product uses "CLAP plus private extensions" as its native format. I found none but the search was shallow.
- Exact CLAP extension-ID naming rules and the `features` string rules (I only saw a search summary; fetch of plugin.h did not mention them).
- Event-registry details for custom event spaces.
- clack release/version status (GitHub Releases section was empty); whether clack-host supports every extension we need (gui host side, track-info, draft ones).
- Whether `vst3` crate can build a working host.
- LV2 UI model and LV2 on Windows.
- AU deprecation status of AUv2 (only forum statements).
- Steinberg press release text (PDF unreadable; title date 2025-10-15 vs filename date 2025-10-29).
- Anything about Ableton or NI intentions on CLAP (no statement found, only forum chatter). The "InMusic bought NI" report is unverified.
- Traktor, rekordbox, Serato plugin hosting: none documented in the manual/FAQ pages read; "not supported" rests on forum posts. Serato's own article was blocked (403).
- Ableton remote-scripts/LOM facts (community docs only); Max for Live availability by edition (third-party comparison).
- rekordbox Link version requirements; Serato Link/MIDI clock current status.
- NKS Hardware Partner Program terms and current NKS SDK terms.
- `clap.webview` draft contents; `clap.transport-control` extension version stability.
- Number of CLAP hosts/plugins today (latest clapdb only showed recent updates).

## 9. Sources (accessed 2026-11-13)

Primary or near-primary:
- https://github.com/free-audio/clap (README, extension lists, MIT licence)
- https://github.com/free-audio/clap/blob/main/include/clap/ext/gui.h
- https://github.com/free-audio/clap/blob/main/include/clap/ext/params.h
- https://github.com/free-audio/clap/blob/main/include/clap/ext/track-info.h
- https://github.com/free-audio/clap/blob/main/include/clap/ext/draft/transport-control.h
- https://github.com/free-audio/clap/blob/main/include/clap/events.h
- https://github.com/free-audio/clap/blob/main/include/clap/plugin.h
- https://github.com/free-audio/clap/blob/main/include/clap/host.h
- https://github.com/free-audio/clap-wrapper
- https://u-he.com/community/clap/
- https://cleveraudio.org/hosts-and-plug-ins/
- https://clapdb.tech
- https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/VST3+License
- https://forums.steinberg.net/t/vst-3-8-0-sdk-released/1011988
- https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical+Documentation/Locations+Format/Plugin+Format.html
- https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical+Documentation/API+Documentation/Index.html
- https://steinbergmedia.github.io/vst3_doc/base/classSteinberg_1_1IPlugView.html
- https://ocl-steinberg-live.steinberg.net/_storage/asset/819253/storage/master/Press%20Release%20-%202025-10-29%20-%20VST%203.8%20-%20EN.pdf (unreadable)
- https://lv2plug.in/
- https://developer.avid.com/aax/
- https://github.com/Celemony/ARA_SDK
- https://webaudiomodules.com/docs/intro/
- https://github.com/prokopyl/clack
- https://github.com/glowcoil/clap-sys
- https://github.com/robbert-vdh/nih-plug
- https://github.com/RustAudio/rust-lv2
- https://github.com/Ableton/link
- https://rekordbox.com/en/support/faq/ableton-link
- https://docs.native-instruments.com/online-guides/traktor-pro-manual/en/advanced-operation-of-traktor
- https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/plugins_supported.htm (seen in search results)

Secondary (treat as unverified):
- https://librearts.org/2024/11/clap-api-two-years-later/
- https://en.wikipedia.org/wiki/LV2
- https://www.soundonsound.com/news/steinberg-adopt-mit-license-vst3
- https://heise.de/-10963451
- https://rekkerd.org/image-line-launches-fl-studio-2024-incl-clap-plugin-support/
- https://www.sweetwater.com/insync/clap-the-new-clever-audio-plug-in-format/
- https://docs.rs/crate/vst3/latest (and lib.rs/crates/vst3)
- https://help.ableton.com/hc/en-us/articles/209071729 (403 on fetch; seen via search summary)
- https://forum.ableton.com/viewtopic.php?p=1823301 (CLAP request thread)
- https://community.native-instruments.com (various threads on VST3, no VST in Traktor)
- https://photonicvelocity.github.io/LiveAPI/ (community Live API docs)
- https://djtechtools.com/2018/06/27/serato-dj-pro-four-ways-for-syncing-with-external-gear
- https://forums.steinberg.net/t/vst-3-sdk-license/201637
- https://www.kvraudio.com/forum/viewtopic.php?p=8976753 (Studio One 7 notes)

## 10. Validation pass (2026-11-13)

Done by an independent checker. Method: fetched primary sources (CLAP repo headers and LICENSE, project and vendor pages, Steinberg portal, crates.io API, vendor manuals) and used web search for the rest. Facts only, nothing copied. "Search summary" means I only saw a snippet, not the page. A 403 or a missing page is stated. Verdicts: confirmed / corrected / wrong / still unverified. No claim was found fully wrong; the corrections are fixes to wording, lists and confidence.

| # | Claim (original wording kept) | Verdict | Source URL | Note |
|---|---|---|---|---|
| 1 | "CLAP is MIT" | confirmed | https://raw.githubusercontent.com/free-audio/clap/main/LICENSE | LICENSE is MIT, copyright Alexandre Bique 2021. u-he and Bitwig pages say MIT, no fees, no membership, never expires. |
| 2 | "pure C ABI", "stable 1.x ... plugin built for one 1.x loads in any 1.x host" | confirmed | https://raw.githubusercontent.com/free-audio/clap/main/README.md | README states the stable ABI and the 1.x to 1.y load rule. Headers are plain C. Latest tag 1.2.10 (13 Jul 2026), https://github.com/free-audio/clap/tags |
| 3 | "governed by the free-audio community (started by u-he and Bitwig)" | corrected | https://github.com/free-audio/clap/blob/main/Contributors.md | Started by u-he and Bitwig: confirmed. No written governance model found (promised for H2 2022 on the u-he page, https://u-he.com/community/clap/). Contributors.md lists 18 people from several companies, no roles. Summary line 2 reworded. |
| 4 | "Today most work comes from one main author (librearts, 2024)" | still unverified | https://github.com/free-audio/clap/blob/main/Contributors.md | Not checked against commit history. Contributors file shows a broad list; 2026 tags show steady releases. To settle: read the contributor graph on GitHub. |
| 5 | Stable extension list (state, params, note-ports, audio-ports, ... thread-pool, track-info, etc.) | confirmed | https://api.github.com/repos/free-audio/clap/contents/include/clap/ext | All 27 ext headers match the report's list; event-registry was missing from it (added). preset-discovery is a factory header, not read. |
| 6 | "Transport event fields: tempo, beat position, seconds, loop bounds, bar start/number, time signature, flags" | confirmed | https://raw.githubusercontent.com/free-audio/clap/main/include/clap/events.h | Also has tempo_inc (the report's "per-sample increment"). Loop bounds exist in beats and seconds. |
| 7 | "state" extension | confirmed | https://raw.githubusercontent.com/free-audio/clap/main/include/clap/ext/state.h | Plugin saves and loads its state through streams. |
| 8 | "gui with win32 window API; host gives parent HWND; SetParent approach; physical pixels" | confirmed | https://raw.githubusercontent.com/free-audio/clap/main/include/clap/ext/gui.h | APIs: win32, cocoa, uikit, x11, wayland. Wayland cannot embed. Header says embedding is the most common mode, supported by all hosts to date. gui is in the stable ext folder. |
| 9 | Host gui callbacks: resize_hints_changed, request_resize, request_show, request_hide, closed | confirmed | same gui.h | Exact five callbacks. |
| 10 | "All are marked thread-safe except as noted" (host gui) | still unverified | same gui.h | The summary I got did not state thread-safety per call. To settle: read the thread-safe tags in gui.h. |
| 11 | "thread-pool extension lets a host share worker threads" | confirmed | https://raw.githubusercontent.com/free-audio/clap/main/include/clap/ext/thread-pool.h | Id `clap.thread-pool`, in ext/ (stable). Host may refuse; plugin must then do the work itself. Header warns it can break hard real-time rules. |
| 12 | "extensions are string IDs plus structs of function pointers; vendors may ship proprietary extensions" | confirmed | https://github.com/free-audio/clap (README), https://www.bitwig.com/stories/clap-the-new-audio-plug-in-standard-201/ | README: create and share your own; ids unique and versioned. Bitwig and u-he pages: companies may offer proprietary extensions. get_extension takes a string id and returns null if unsupported (plugin.h). |
| 13 | "official ones use clap.$NAME/$REV" (search summary only) | still unverified | https://raw.githubusercontent.com/free-audio/clap/main/include/clap/plugin.h | plugin.h defines no id format. Saw `clap.thread-pool` without a revision suffix. To settle: read ids in several ext headers (for example params.h). |
| 14 | "a custom feature such as x-deck is the likely route" | confirmed | same plugin.h | `features` is an "arbitrary list of keywords". No prefix rule. Gap filled. |
| 15 | "event spaces can be registered through the host's event registry" | corrected | https://raw.githubusercontent.com/free-audio/clap/main/include/clap/ext/event-registry.h | Only a query call exists: plugin asks the host for a space id by name; unknown gives UINT16_MAX. No register call. The host defines spaces. Sections 3.1 and 5.1 fixed. |
| 16 | Draft list: "resource-directory, extensible-audio-ports, tuning, triggers, transport-control, webview" | corrected | https://api.github.com/repos/free-audio/clap/contents/include/clap/ext/draft | 18 draft headers; the report named 6. Others include undo, scratch-memory, project-location, flush-events, param-hovered. Fixed in 3.1. |
| 17 | "transport-control extension version stability" (unverified item) | confirmed | same draft listing | Still draft in the repo, so not frozen. webview.h is in the draft folder too. |
| 18 | "clap.webview draft contents" (unverified item) | still unverified | same draft listing | Header exists; I did not read it. To settle: read draft/webview.h. |
| 19 | "cockos.reaper_extension ... listed in the CLAP README as third-party" | still unverified | https://www.kvraudio.com/news/56611 | Reaper's use of the id comes from REAPER 6.71 notes via a search summary. I did not see it in the CLAP README fetch. To settle: search the README text, or the REAPER changelog. |
| 20 | "VST3 SDK is MIT since 3.8; GPLv3 and proprietary no longer offered" | confirmed | https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/VST3+License.html | Page text matches exactly. Page gives no date. |
| 21 | "3.8.0 released 2025-10-21 (changelog 2025-10-20)" | confirmed | https://forums.steinberg.net/t/vst-3-8-0-sdk-released/1011988 | Changelog 20 Oct 2025, forum post 21 Oct 2025, "open source, MIT". |
| 22 | Press release date conflict 2025-10-15 vs 2025-10-29 | still unverified | (PDF not re-read) | Not retried; the relicensing is settled by claims 20 and 21, so low value. |
| 23 | "separate C API repository linked from Steinberg docs (not examined)" | confirmed | https://github.com/steinbergmedia/vst3_c_api | Gap filled: exists, generated from the C++ API, LICENSE.txt is BSD 3-Clause (2025). README still says "same dual license" (stale). |
| 24 | Hosts: Bitwig | confirmed | https://cleveraudio.org/hosts-and-plug-ins/ , Bitwig page above | Co-initiator and host. |
| 25 | Hosts: Reaper ("CLAP from v1.0") | confirmed | https://cleveraudio.org/hosts-and-plug-ins/ | Listed host. First CLAP in REAPER is 6.71, 28 Nov 2022, from KVR/Wikipedia (secondary). "From v1.0" in the report meant CLAP 1.0. |
| 26 | Hosts: FL Studio (CLAP in FL Studio 2024) | confirmed | https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/plugins_supported.htm | Manual lists CLAP for Windows and macOS; CLAP plugins open in the Fruity Wrapper. The 2024 date stays secondary (rekkerd). |
| 27 | Hosts: Studio One (CLAP in 7.0.0, Oct 2024, forum copy of notes) | confirmed | https://cleveraudio.org/hosts-and-plug-ins/ | Listed on the CLAP project's host page. The 7.0.0 date (9 Oct 2024) stays a forum copy of the release notes. Product is now sold as Fender Studio Pro (secondary); its 8.x notes mention CLAP. Official notes not read. |
| 28 | "13 hosts, 68 plugin vendors (as of Nov 2024)" and the host names | still unverified | https://cleveraudio.org/hosts-and-plug-ins/ | The 13 host names match exactly. The count 68 and the Nov 2024 date were not shown in my fetch; the page is clearly stale (clapdb lists newer hosts). Number of CLAP hosts and plugins today also unverified. To settle: count clapdb entries. |
| 29 | "Surge XT ships CLAP" | confirmed | https://surge-synthesizer.github.io/ | CLAP on Windows, macOS and Linux; release 1.3.4; GPL-3.0 (https://github.com/surge-synthesizer/surge). |
| 30 | "Dexed ships CLAP (secondary, unverified)" | confirmed | https://github.com/asb2m10/dexed | Own changelog: CLAP support from 0.9.7. GPL-3.0. Page does not list formats per platform. Upgraded from unverified. |
| 31 | "Vital Audio is listed as a vendor but no product page confirms a Vital CLAP build" | still unverified | https://vital.audio/ | The official page lists no formats. A vendor-forum thread titled "Clap version issue" and KVR posts point to a CLAP build since late 2022 (search summary). Not a primary confirmation. To settle: Vital's download page or installer contents. |
| 32 | "no confirmed CLAP drum machine" | still unverified | https://clapdb.tech | One name match only ("Mininn Drum"). To settle: open that entry. |
| 33 | clack: "Releases section empty on GitHub page" (implied: not released) | corrected | https://crates.io/api/v1/crates/clack-host | Published: clack-host 0.2.0, updated 2026-09-12, MIT OR Apache-2.0, 62,004 downloads. GitHub README: feature-complete, breaking changes still possible (confirmed, https://github.com/prokopyl/clack). |
| 34 | "whether clack-host supports every extension we need (gui host side, track-info, draft ones)" | still unverified | https://github.com/prokopyl/clack | README says stable extensions are covered; drafts and gui host-side not checked. To settle: read the clack-extensions feature list. |
| 35 | clap-sys: MIT/Apache-2.0, "no stated version" | confirmed | https://crates.io/api/v1/crates/clap-sys | Gap filled: 0.5.0, Jan 2025, 355,027 downloads. Repo has no releases and no maturity statement (https://github.com/glowcoil/clap-sys). Last crate update predates CLAP tags 1.2.7 to 1.2.10. |
| 36 | nih-plug: ISC framework, VST3 bindings GPLv3, maintenance mode, Codeberg fork | confirmed | https://github.com/robbert-vdh/nih-plug | All three statements are in the README. |
| 37 | vst3 crate: MIT OR Apache-2.0, v0.3.0 Dec 2025 | confirmed | https://crates.io/api/v1/crates/vst3 | 0.3.0 updated 2025-12-07; 196,729 downloads. |
| 38 | "whether the vst3 crate can build a working host" | still unverified | https://crates.io/api/v1/crates/vst3 | Not tested. To settle: build a small host against it. |
| 39 | clap-wrapper: MIT; CLAP to VST3/AUv2/AUv3/AAX/standalone; not the reverse; .wclap | confirmed | https://github.com/free-audio/clap-wrapper | README confirms all of this. |
| 40 | ARA 2: Apache 2.0, extension to VST3, AU, AAX and CLAP | confirmed | https://github.com/Celemony/ARA_SDK | ARA AAX part lives in Avid's SDK. |
| 41 | AAX: GPL3 or Avid licence; signing via Avid/PACE | confirmed | https://github.com/free-audio/clap-wrapper | Via clap-wrapper README. Avid's own page not re-read. |
| 42 | "AudioUnitSDK Apache 2.0" | confirmed | https://github.com/free-audio/clap-wrapper | Via clap-wrapper README. |
| 43 | "AU deprecation status of AUv2 (only forum statements)" | still unverified | https://developer.apple.com/documentation/audiotoolbox/migrating-your-audio-unit-host-to-the-auv3-api | No Apple statement of deprecation found. Apple docs call AUv3 the current model and describe a bridging layer. Irrelevant to Windows. |
| 44 | LV2: "Licence ISC (Wikipedia infobox)" | still unverified | https://lv2plug.in/ | The LV2 site says "permissively licensed" and names no licence. To settle: read the spec repo LICENSE file. |
| 45 | "LV2 UI model and LV2 on Windows" | still unverified | https://lv2plug.in/ | Site says "all major platforms", platform-native UI extension; no Windows detail. To settle: find a Windows LV2 host. |
| 46 | "Mixxx hosting LV2 matters because Mixxx is a DJ app" | corrected | https://djtechtools.com/2018/09/19/mixxx-2-2-beta-gui-scaling-lv2-fx-plugins-faster-development-cycles/ | In 2018 Mixxx had LV2 on Linux and macOS, not Windows, and no plugin GUI. Current status unverified (secondary source, old). |
| 47 | Ableton Live: "VST2, VST3 on Windows (AU on macOS); no CLAP found" | confirmed | https://www.ableton.com/en/manual/using-plug-ins/ | Ableton's manual: VST2 and VST3 on both Windows and macOS, AU on macOS only, no CLAP. (The help article was a 403; the manual page was used.) |
| 48 | "Ableton: no official statement on CLAP" | confirmed | https://www.ableton.com/en/live/all-new-features/ | No statement found. Live 13 features page mentions ARA 2 only. Press (Nov 2026): Live 13 in public beta, release early 2027. Forum "Ableton looking into it" (2022) remains an unsourced forum post. |
| 49 | "NI: no official CLAP statement found" | confirmed | (search, no primary page) | Search found none. This is absence of evidence. To settle: ask NI or read Kontakt/Komplete Kontrol format notes. |
| 50 | "NI hosts VST3 in Komplete Kontrol and Maschine (NI community posts)" | still unverified | (not rechecked) | Not part of this pass. To settle: NI system requirements pages. |
| 51 | "A 2026 report that InMusic bought NI is unverified" | corrected | https://www.musicbusinessworldwide.com/native-instruments-acquired-by-inmusic-owner-of-akai-and-moog-three-months-after-entering-insolvency/ | Many outlets report inMusic signed an agreement on 7 May 2026 to buy NI (Kontakt, Maschine, Traktor, iZotope, Plugin Alliance, Brainworx) after NI's insolvency. Seen via search summaries only; no press release read; closing date not confirmed. Upgrade: widely reported. |
| 52 | "Traktor Pro 4: None [no VST/CLAP hosting] (unverified)" | still unverified | https://docs.native-instruments.com/online-guides/traktor-pro-manual/en/advanced-operation-of-traktor | The manual page is silent on plugin hosting. NI's product page lists NI effects only (search summary); forum users say no VST. No official "not supported" line found. Strong circumstantial. To settle: Traktor system FAQ or NI support. |
| 53 | "Link overrides incoming MIDI clock, Traktor can still send MIDI clock" | confirmed | same Traktor manual URL | Exact. Also: Link makes the Master Clock follow the Link timeline; BeatSync is recommended. |
| 54 | "rekordbox 7: no VST/CLAP hosting found" | still unverified | https://rekordbox.com/en/support/faq/ableton-link | Official FAQs searched: nothing on third-party plugins either way. Link limits not re-read. To settle: rekordbox manual feature list. |
| 55 | "Serato DJ Pro: no arbitrary third-party VST FX (user post)" | still unverified | https://support.serato.com/hc/en-us/articles/360001446375-Plugins-Compatible-plugins-and-installation | Fetch gave 403. Search summary: the article is about Serato Studio, which hosts 64-bit VST2, VST3 and AU. A Serato forum user says DJ Pro does not. New fact (secondary): Serato Studio does host plugins. To settle: open the article in a browser. |
| 56 | "Ableton Link: dual GPLv2+/proprietary, header-only C++17, no C API or Rust bindings in README" | confirmed | https://github.com/Ableton/link | All as stated. The README says "good C++17 support" for compilers. |
| 57 | "Link Audio ... new and interesting but unexamined" | confirmed | https://github.com/Ableton/link | Gap filled: apps announce and discover audio channels and exchange audio aligned to the shared timeline; use LinkAudio.hpp. Details (latency, format) unread. |
| 58 | Ableton remote scripts / LOM facts; Max for Live by edition | still unverified | (not attempted) | Community docs only. To settle: Ableton's Max for Live and Live manual pages. |
| 59 | rekordbox Link version needs; Serato Link/MIDI clock status | still unverified | (not attempted) | To settle: rekordbox and Serato release notes. |
| 60 | NKS partner programme and SDK terms | still unverified | (not attempted) | To settle: NI developer pages. |
| 61 | WAM 2: 40+ plugins, no fixed licence | still unverified | (not attempted) | Low value for a Windows Rust engine. |
| 62 | "No host/product uses CLAP plus private extensions as native format" | still unverified | (searched in the original; not repeated) | Absence claim. REAPER's own extension is the nearest case. To settle: ask the CLAP community channel. |

### Tally

62 rows: 33 confirmed, 6 corrected, 0 wrong, 23 still unverified.

### Corrections that change or sharpen a recommendation

1. Custom event spaces (row 15): the plan to use extra event spaces only works where we are the host. Fine for the core, useless for third-party hosts. Private extensions and `features` strings stay the right route.
2. clack is published (row 33): the Rust risk is lower than the report said. Hosting through `clack-host` 0.2.0 is a normal crate dependency. The risk of breaking changes stays.
3. Governance (row 3): CLAP has no written governance. Pin to a tagged release (1.2.10 now) and vendor the headers; do not rely on a body to steer changes.
4. Draft list (row 16): `undo`, `scratch-memory`, `project-location`, `flush-events` and `param-hovered` exist as drafts and may matter to a DJ or mixer module. Track them, do not depend on them.
5. VST3 C API (row 23): a C-level VST3 host is possible, so the "heavy C++" objection to a later VST3 adapter is weaker. Recommendation order unchanged.
6. NI (row 51): NI is now reported as owned by inMusic. This does not change the CLAP stance, but it makes NI's format plans less predictable.
7. Mixxx (row 46): do not count on Mixxx as a precedent for Windows plugin hosting.

### Still unverified after a real attempt

Rows 4, 10, 13, 18, 19, 22, 28, 31, 32, 34, 38, 43, 44, 45, 50, 52, 54, 55, 58, 59, 60, 61, 62. What would settle each is in its note.
