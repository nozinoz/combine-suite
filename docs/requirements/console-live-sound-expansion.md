# Requirement Spec: Combine : Console — Live Sound, Show Automation & Utilities

**Status:** Draft (Direction Locked: Unified `Combine : Console`)  
**Date:** 2026-12-07  
**Scope:** `apps/console` (**Combine : Console**), `apps/combine-link` (shared MIDI/clock/connection bus), `crates/combine-engine`, `crates/combine-io`, `crates/combine-wave`  
**Source:** User requirements session (2026-12-07)

---

## 0. Product Direction Decision (2026-12-07)

> "drop 'DYLANMAUDIO'    the name is to be Combine : Console.    with a mix of all of these features in it.   yes it will be big.    but managing multiple audio streams will be a huge challenge."
> — User decision (2026-12-07)

> "some of these elements will fall into 'Combine: Link'"
> — User decision (2026-12-07)

- **Product Name:** **Combine : Console** (replaces any `DYLANMAUDIO` branding from the reference mockups).
- **Split Between `Combine : Console` and `Combine : Link`:**
  - **`Combine : Link`** (always-on tray / menu-bar connectivity & trigger daemon): hosts the shared **dLive / Console MIDI Bridge & Monitor**, **Time Code Tool** (LTC/MTC), **Talk Light Trigger (TLT)**, **Pilot Tone Trigger (PTT)**, and the **Stream Deck / Bitfocus Companion** state bus—alongside its existing LAN sync, audio/clock/telemetry transport, and Combine Assist roles.
  - **`Combine : Console`** (full FOH & live-sound workstation): hosts **Show Control** (timeline & cue-list console automation), **Show Recorder** (multitrack live DAW, 2-track mastering, virtual soundcheck), and **FOH Monitor** (DECKS telemetry/overload/broadcast).
- **Primary Engineering Challenge:** Managing multiple concurrent audio streams cleanly without glitches, clock drift, or RT-thread blocking.

---

## 1. Recorded Requirements (Verbatim User Notes)

All eight items below are recorded verbatim from the user session (2026-12-07):

### 1.1 Console Show Automation (Timeline + Cue List + Timecode)
> "1. Complete console automation programmed on a timeline, locked to timecode or fired from a cue list. Every fader, mute, Scene, Action and send, programmed against your show’s own audio and fired exactly when the show gets there — drop in anywhere and the desk is right. The dLive is the first console; more are on the way."
> — User session (2026-12-07)

### 1.2 Live-Sound Multitrack DAW & Virtual Soundcheck
> "2. The DAW built for live sound. A robust record and playback solution with direct console integration, and in-built mix post-processing. Every channel from any console to its own file, the desk’s 2-track through a full mastering chain as it records, and the night played back out for a virtual soundcheck. No paid upgrades."
> — User session (2026-12-07)

### 1.3 Free MIDI Bridge, Console-Language MIDI Monitor & Shared Connection
> "3. Free MIDI between your Mac or PC and the dLive, with real connection status, errors in words, and a live MIDI Monitor that reads every fader, mute, Scene, EQ and send in console language instead of hex. One connection the other apps share — and full Stream Deck control of the dLive, with the console’s state on the keys."
> — User session (2026-12-07)

### 1.4 Pilot Tone Failover Trigger (Software Switching, No Hardware)
> "4. A pilot tone drops — a playback machine, a Waves server, a plugin host — and your dLive switches to the backup you already built: main/backup playback or the "inserts out" scene, with no switching hardware."
> — User session (2026-12-07)

### 1.5 Timecode Tool (LTC / MTC Health, Routing, Master & WAV Render)
> "5.Read incoming LTC or MTC and see how healthy it is; send it on clean as LTC, MTC or both, at any frame rate; or be the timecode master and render LTC to a WAV. A far steadier endpoint than piping LTC straight into a DAW. Works with any console."
> — User session (2026-12-07)

### 1.6 Menu-Bar Utilities (Mac & Windows) & Licensing Note
> "6. menubar utilities. Talk Light Trigger + Pilot Tone Trigger, plus MIDI Bridge — the dLive menu-bar set, on Mac and Windows. One key unlocks both paid apps. TLT, PTT and Time Code Tool."
> — User session (2026-12-07)

### 1.7 Stream Deck Control Across Every App
> "7. Stream Deck control for every app. dLive and every app on Stream Deck keys, with the state back on the keys — names, colours, levels, the current Scene, talkback and failover."
> — User session (2026-12-07)

### 1.8 Integration in DAW
> "8. integration in DAW."
> — User session (2026-12-07)

### 1.9 Live Streaming & YouTube/VOD Session Recording
> "The one element that's missing is streaming to YouTube, streaming to Twitch, and other streaming platforms, live streaming as well as recording the session for playback later on YouTube."
> — User session (2026-12-07)

- **Live Streaming Targets:** Stream directly to **YouTube**, **Twitch**, and other RTMP/RTMPS/SRT platforms (extending the existing out-of-process broadcast offload in `apps/console/src/foh_io.rs`), fed from the mastered 2-track mix (with optional video/scene/track-info overlay).
- **VOD / YouTube Playback Archive:** Simultaneously record a ready-to-upload session archive (audio/video or mastered stereo + YouTube-compatible chapter timestamps derived from `Show Recorder` / `DECKS` cue markers) for later YouTube playback.

---

## 2. Reference Mockups & Observed Components (2026-12-07)

Four reference designs were provided alongside the requirements (rebranded to **Combine : Console** per the 2026-12-07 decision), defining the concrete UI and component boundaries:

### 2.1 `Console Control` (Requirement #1 — Show Automation)
- **Header & Modes:** `Edit | Show Mode` toggle, `LTC / REF` timecode lock (`01:01:12:08 · 25 fps`), `Chase on — console matches`, `CHASE`, `Conform Console`, `Panic`.
- **Toolbar:** `INSERT` tools, `Undo/Redo`, Next/Then cue preview, `SNAP` (`Free | Frame | Grid | Beat`), `Sync from Console`, `Preflight`, `Mixer`, `Settings`, and `MARKS` (`+ Marker`, `+ Region`, `Song structure`, `Lighting`, `+ Lane`, `List`).
- **Lanes:** `REFERENCE AUDIO` (`Show Mix.wav` with waveform & L/R meter), `SCENES` (`Main scenes`), `ACTIONS` (`FX Recalls`), and `CONSOLE` (`Inputs` — Fader, Mute, HPF frequency; `DCAs` — Fader, Mute).
- **Footer:** `SELECTED CUE`, `RANGE` (`Copy`, `Paste`, frame nudge, `Clear`), `LANE` status, `Quick Reference →`, `Send feedback`, `Export log`.

### 2.2 `Show Recorder` (Requirement #2 — Live-Sound Multitrack DAW)
- **Header & Transport:** `Lock` mode, timecode (`LTC` / `MASTER` / `AUTO`, `25 fps`), `REC Take N`, audio device status (e.g., `Dante Virtual Soundcard · 48 kHz`), `MIDI` indicator.
- **Views:** `Tracks | Patch Matrix | Mixer | Processing`, `Sync from Console`, `Before You Record`, `Settings`, `MARKS`.
- **Track Groups:** `SUB-MIXER AND SYNC` (`L/R Mix`, `Video`, `Ambient Mics`, `Click`, `LTC`) and `INPUTS` (numbered console channels with arm, input patch, `M`/`S`/solo, meter, and color-coded waveforms).
- **Right Inspector:**
  - `RECORDING`: remaining disk time, armed channel count, MB/s, 10 s pre-record, **dual-disk redundant copy** (e.g., local disk + external `SHOW SSD`), `Format` (`WAV 24-bit`), `Record rate`, optional real-time `Sample rate conversion` (e.g., `96 kHz → 48 kHz`), `Schedule...`.
  - `MARKERS & REGIONS` (`CTRL+ALT+M`).
  - `CONSOLE SCENES`: `Linked: scene recalls during a take become markers` + `Recall scenes in playback (virtual soundcheck)`.

### 2.3 `MIDI Bridge - dLive` (Requirements #3, #6, #7 — Shared Connection & Utilities)
- **Status & Controls:** Connection card (`Connected`, `192.168.1.70:51325`, activity summary), `Stop Bridge`, `Restart Bridge`.
- **MIDI Activity & Monitor:** `TX` / `RX` indicators, live activity preview, `Show MIDI Monitor...` (console-language readout), `Open Log`.
- **Connection Settings:** `Console IP`, `Port` (`51325`), `Base MIDI Channel`, `Auto-reconnect`, `Verbose logging`, `Start at login`.
- **Integrations:** `HINTS`, `BITFOCUS COMPANION` status indicator (supporting Stream Deck bi-directional state).

### 2.4 `Time Code Tool` (Requirements #5, #6, #7 — LTC/MTC Health, Bridge & Master)
- **Readout & Status:** Large timecode display (`01:12:44:17`), `Locked` pill, frame rate pill (`25`), `Read Timecode | Generate Timecode` mode switch, `Stop`.
- **Input & Health:** `LTC (audio) | MTC (MIDI)` selector, `Audio Device` + `Channel` + `Rescan devices`, live `SIGNAL LEVEL` meter (`-14.7 dB`, `-60 dB..0 dB`), `Discontinuities` counter, `Locked` duration (`4.0 s`), `Reset`.
- **Collapsible Sections:** `OUTPUT` (re-send clean LTC/MTC), `GENERATE LTC FILE` (render LTC to WAV), `LICENCE`, `HINTS`, `BITFOCUS COMPANION`, `OPTIONS`.

### 2.5 Mixer, FX Rack & Built-In Plugin Visual Inspiration (3 Renders, `PULSTAR` Reference)
- **Arrangement & Mixer Chrome:** Shared dark-slate UI with color-coded track/fader rails, top transport/BPM/key/output meter bar, bottom-left **channel FX Chain Rack** (showing total chain latency e.g. `1.73 ms` + `SAVE` + `GRAPH`), and bottom `CPU / Sample Rate / Buffer / LOW LAT` status strip.
- **Mixer View:** Per-channel `SENDS`, clickable inline `INSERTS` stack, dual L/R meters, `S`/`M`, bus routing (`-> MASTER`, `-> DRUM BUS`), return channels (`A · REVERB`), and `MASTER` strip (`Multiband Comp`, `Limiter`, `LUFS`).
- **Built-In DSP / Plugin Suite Aesthetic:** Unified dark cards with character/mode selectors on the left, live visualizers (spectrum, gain-reduction trace, pitch wheel, oscillator/mod matrix) and clean rotary/toggle controls:
  - **EQ** (`Parametric | Console | Air | Tube`, `Prop-Q`, `2x OS`)
  - **Compressor** (`Clean | FET | Opto | Vari-Mu`, live GR trace + analog meter, `2x OS`, `Sidechain`)
  - **Space Tune** (pitch/formant correction, `0.67 ms` low-latency mode)
  - **Space Synth** (poly/mono/legato, oscillator/filter/mod matrix — aligns with Combine's planned `Synthesizer` V2-096)

---

## 3. Core Engineering Challenge: Managing Multiple Audio Streams

Because **Combine : Console** combines multitrack I/O, real-time triggers, timecode audio, and DECKS telemetry, it must safely manage multiple concurrent audio streams:

1. **Multitrack Console I/O (Virtual Soundcheck & Show Recorder):** 22–64+ channels from ASIO / Dante Virtual Soundcard / CoreAudio, with optional real-time sample rate conversion (`96 kHz → 48 kHz`), 10 s pre-record ring buffers, and dual-disk redundant 24-bit WAV writing.
2. **2-Track Mastering Chain:** Live stereo mix bus through real-time post-processing while recording.
3. **Timecode Audio Stream (LTC):** Dedicated low-jitter audio input/output channel for LTC decoding, health/discontinuity tracking, and clean LTC re-generation.
4. **Detection Streams (Pilot Tone & Talk Light):** Dedicated channel/bus watchers for pilot tone dropout (failover trigger) and talkback/mic trigger detection.
5. **DECKS FOH PCM Tap (`\\.\pipe\combine-pcm-tap`):** Existing non-RT stereo feed from `apps/decks` when running alongside DECKS.

### Architectural Guardrails for Multi-Stream Audio
- **One Master Audio Graph / Lock-Free Ring Bus:** Never spin up competing uncoordinated audio callbacks per feature. Capture from the audio interface once per device in a real-time callback, fan out via lock-free SPSC/SPMC ring buffers (`TapRing`-style) to:
  - Disk writer thread (multitrack + redundant SSD copy)
  - LTC decoder / generator
  - Pilot Tone & Talk Light detectors
  - UI metering / waveform peak accumulator
- **Explicit Clock & SRC Domains:** Isolate interface clock rate (e.g., 96 kHz) from recording/LTC/tap domains with deterministic resampling on worker/bus boundaries, never allocating on the audio thread.
- **Modular Feature Tabs / Modes Inside `Combine : Console`:** Keep the UI organized into clear workspaces (e.g., `FOH Monitor`, `Show Control`, `Show Recorder`, `Timecode & Bridges`) so the feature set stays navigable even as the app grows.

---

## 4. Remaining Open Questions

1. **DAW Integration (#8):** Clarify whether #8 means syncing with external DAWs (Reaper/Pro Tools/Logic via LTC/MTC/MIDI/markers) or tight internal linking between `Show Recorder` takes and `Show Control` automation lanes.
2. **Cross-Platform Priority:** Confirm Windows-first (matching current Combine Suite) vs. simultaneous macOS build for `Combine : Console` and the menu-bar utilities.
3. **Free vs. Paid Boundary:** Reconcile *"No paid upgrades"* (#2), *"Free MIDI"* (#3), and *"One key unlocks both paid apps. TLT, PTT and Time Code Tool"* (#6).
