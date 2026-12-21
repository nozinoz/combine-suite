# Requirement & UI Spec: Combine : Console — FOH Mixing & Mastering Session View

**Status:** Locked (Visual Mockup Review Pending Build)  
**Date:** 2026-12-21  
**Scope:** `apps/console` (**Combine : Console**), `apps/decks` & `crates/combine-io` (multi-bus DECKS PCM tap), `crates/combine-engine` (built-in DSP & VST3 host integration)  
**Source:** User requirements session (2026-12-21)  
**Visual Reference:** Ableton Live 12 Session View screenshot (provided 2026-12-21) + DECKS / Combine Design System tokens (`docs/reference/requirements/specs/design-system-note.md`, `apps/decks/app/src/widgets.rs`, `apps/console/src/ui.rs`)  
**Visual Mockup:** `docs/assets/console-foh-mockup.png`

---

## 1. Product Role & Core Direction

**Summary of user direction (2026-12-21):** **Combine : Console**'s main screen adopts ~95% of the visual layout and proportions of Ableton Live's Session View, adapted strictly into a **FOH mixing console and mastering desk** styled with Combine's existing Design System colors and typography (`apps/console/src/ui.rs`). It is not a performance or clip-launching tool.

> "its only a FOH mixing console/control deck, it is not a performance tool, all the different performance tools and analogue signals are directed into this \"console\", monitoring and shaping the final signal prior to sending to PA and/or prior to sending to streaming services/youtube/twitch etc"
> — User requirements session (2026-12-21)

> "I dont want to be connecting or performing from this tool, the screenshot is a visual representation for layout.   we need to prioritise signal levelling, tuning, colouring, trimming and mastering. also incorporating VSTs to assist in better mastering controll."
> — User requirements session (2026-12-21)

> "option 1 and 4.   id like a full mult channel console that is expandable, where I can assign each channel to either the entire 'Decks' output or to a single 'deck' from 'Decks'.  theme being configuratbility."
> — User requirements session (2026-12-21)

> "option 1 - Aggregate Sub-Bus (Recommended — No Double-Summing).    noting there could be a scenera where 2 or more instances of decks could be routing to the 'Console'"
> — User requirements session (2026-12-21)

### Non-Goals for the Main Screen
- No MIDI note/clip authoring, clip looping, or performance launching.
- No instrument synthesis workflow in the main desk view (focus is signal leveling, trimming, tuning, coloring, routing, and mastering).

---

## 2. Visual Layout Mapping (Screenshot -> Combine : Console)

The window aligns with DECKS and Combine's neutral charcoal Design System (`BG #0F0F0F`, `PANEL #181818`, `PANEL_DEEP #121212`, `ROW #1F1F1F`, `BLOCK #262626`, `BORDER #363636`, `DIVIDER #3A3A3A`, `KNOB_BODY #3C3C3C`, `KNOB_ARC #B8B8B8`, `KNOB_PTR #D9D9D9`, square panels, 2 px button corners, dark strip headers with 3 px muted color bars, and studio-muted highlights toned down 1–2 shades with zero neon glow) and `Segoe UI Semibold` typography while preserving Ableton's vertical mixer proportions:

### 2.1 Top Menu, Header & Workspace Strip
1. **Menu Bar:** `File  Edit  Channels  Routing  VST3  View  Tools  Help`
2. **Ableton-style Transport / FOH Header:**
   - Left: `Link` status pill, `Tap` + `Master BPM`, phase nudge, time signature / meter info, `Timecode` (`LTC/MTC`), `Transport / Rec` (`Play`, `Stop`, `Rec` for Show Recorder / VOD), `Audio Engine` (`ASIO/WASAPI · Sample Rate · Buffer`).
   - Right: `Gig Mode` lock switch, `+ Add Channel` quick button, and Ableton-style section visibility toggles (`Snap` Snapshots, `I-O`, `S` Sends, `R` Returns, `D` Device Rack).
3. **Workspace Switcher Strip (directly below Header):**
   - Keeps existing `WorkspaceTab` views reachable without losing the Ableton header geometry: `Console Mix` (main screen) | `Show Control` | `Show Recorder` | `Timecode & Bridges` | `FOH Cal`.

### 2.2 Upper Column Stack (Replacing Ableton's Clip Grid)
User chose a hybrid of **Channel Strip Processing**, **Collapsible FOH Snapshots**, **Tactile Rotary Shaping**, and **Tall Precision Faders**:
1. **Collapsible FOH Snapshot Matrix (Rows 1–3, toggleable):**
   - Quick-recall desk states (`Soundcheck`, `Opener`, `Headliner`) with per-channel snapshot participation indicators and recall triggers in `PA Main`.
2. **Gain, Low-Cut & 3-Band Shaping Block (`EQ/Trim`, toggleable):**
   - **GAIN / TRIM** rotary knob with live dB ring + numeric readout, **LC** (Low-Cut / HPF) illuminated toggle + frequency dropdown (`30 Hz`..`160 Hz`), **Phase Invert (`Ø`)**, and **SAT** (color/saturation) toggle.
   - **3-Band Quick EQ** rotary knobs (`LOW`, `MID`, `HIGH`) with numeric dB readouts directly on the strip.
3. **Insert / VST3 Slot List:**
   - Up to 4–6 stacked slots per channel/bus/master showing built-in DSP (`Trim & Color`, `Console EQ`, `Dyn Comp`, `Room EQ`, `Feedback Notch`, `TP Lim`) and loaded `.vst3` plugins with status LED, one-click bypass, and `Open GUI`.

### 2.3 Expandable Multi-Channel Strips + Drop/Add Zone
- **Starter Channel Configuration (expandable to 32 channels with horizontal scroll, Aggregate Sub-Bus topology with zero double-summing):**
  1. `1 · DECKS #1 A` (assigned to `DECKS #1 · Deck A` -> `Audio To: Bus A (DECKS Sum)`)
  2. `2 · DECKS #1 B` (assigned to `DECKS #1 · Deck B` -> `Audio To: Bus A (DECKS Sum)`)
  3. `3 · DECKS #2 Mix` (assigned to `DECKS #2 · Main Mix` — independent second DECKS instance -> `PA + Stream`)
  4. `4 · Ext In 1/2` (hardware ASIO/WASAPI stereo line input -> `PA + Stream`)
  5. `5 · Mic / Talk` (mono FOH mic / talkback with HPF & VoiceEnhance option -> `PA + Stream`)
- **Drop / Add Strip Zone (`+ Add Channel / Drop Input or VST3`):**
  - Drag/click to add new input channels (`DECKS #1..#4` Main Mix or `Deck A–H`, hardware `ASIO/WASAPI` inputs), sub-buses, or drop a VST3 plugin / DSP module directly onto a channel.
- **Returns / Sub-Buses (`A` & `B`, expandable):**
  - `A · DECKS Sum` (aggregates individual per-deck channels post-Console EQ/VST3 before `PA Main` & `Stream Out`) and `B · Ambience` (room/FX return).
- **Double-Sum Guard (Per-Instance):** If raw `DECKS #N · Main Mix` and any individual `DECKS #N · Deck X` on the **same** instance `N` are both unmuted and routed out simultaneously, Console flags a per-instance `DOUBLE-SUM GUARD` warning. Different instances (`DECKS #1` vs. `DECKS #2`) mix independently without conflict.

### 2.4 Interactive I/O, Sends & Mixer Controls (Per Strip)
- **`Audio From` Configurability:** Dropdown per channel allowing assignment to:
  - Entire `DECKS #N · Main Mix` (`N = 1..4`, supporting multiple concurrent DECKS instances)
  - Any single `DECKS #N · Deck A..H` via low-latency multi-bus IPC tap *or* hardware/virtual ASIO channel pairs
  - Hardware `ASIO` / `WASAPI` / `Dante` inputs (`Ext. In 1`, `1/2`, `3/4`, ... up to 64 ch)
  - Sub-Bus / Return loopback (`Bus A · DECKS Sum`, `Bus B · Ambience`)
- **Monitor Mode:** `In | Auto | Off`
- **`Audio To` Routing:** `PA + Stream`, `PA Only`, `Stream Only`, `Bus A/B`, `No Output`
- **Sends:** `PRE / POST` toggle + rotary knobs (`A`, `B`, expandable with `+` return buses)
- **Standardized Mixer Fader Bank (strict horizontal alignment across all strips, never hidden):**
  - **PAN / BAL Slider:** Horizontal pan slider with center tick and numeric readout (`L..C..R`)
  - **Visible Action Matrix (clear pressed vs. unpressed illumination):**
    - Row 1: **`M`** (Mute — red), **`S`** (Solo — amber), **`🎧`** (Headphone Cue — cyan)
    - Row 2: **`PFL`** (Pre-Fader Listen — blue) & **`AFL`** (Post-Fader Listen — purple)
  - **Readout & Clip Row:** Numeric fader level (`dB`) + **`CLIP`** peak alert LED
  - **Segmented Stereo Meters (left) + Long-Throw Fader (right):** Segmented L/R peak/RMS meters alongside machined fader cap and `+10, 0, -12, -24, -36, -48, -∞` dB scale, anchored by the bottom channel color bar.

### 2.5 Dual Master Section (`PA Main` & `Stream Master` + `Cue Out`)
Separate output strips on the right matching the Master column silhouette:
- **`PA Main`:**
  - `Cue Out` & `Main Out` hardware device channel selectors
  - Room EQ / Feedback Notch & PA True-Peak Limiter status (`Ceiling -0.3 dBTP`, `GR`)
  - PA Master fader + stereo meter + `Solo` clear + `Cue` headphone volume dial
- **`Stream Master` (YouTube / Twitch / VOD):**
  - Independent `Stream Out` target (`YouTube`, `Twitch`, `RTMP`, `VOD Archive`)
  - Integrated **LUFS** readout (target `-14.0 LUFS`) + independent Stream Trim / True-Peak Limiter (`-1.0 dBTP`)
  - Stream Master fader + stereo meter + live `ON AIR` / `REC` indicator

### 2.6 Bottom Device / Detail Rack & Status Bar
- **Bottom-Left Panel (Browser / Channel Summary):**
  - Switchable between **DSP & VST3 Browser** (built-in Combine DSP + scanned `.vst3` list for click/drag insertion) and **Channel Strip Overview**.
- **Bottom-Right Panel (Device Rack / Health Toggle):**
  - **Device Rack View (default):** Horizontal chain of interactive device cards for the selected channel/bus/master (`Trim & Color`, `Console EQ`, `Dynamics / Multiband`, `Room EQ / Notch`, `True-Peak Limiter`, plus **VST3 Wrapper Cards** with `Open VST GUI`, `Bypass`, `Wet/Dry`, and latency in ms).
  - **Health / Overload & Flight Dumps Toggle:** One-click header switch inside the bottom panel revealing `apps/console`'s Health & Overload telemetry, 60s busy-ratio graph, Flight Recorder dumps, and Guest QR monitor.
- **Bottom Status Bar:**
  - `(i)` contextual hint/status message, selected channel pill (`1 · DECKS Mix`), audio callback busy %, sample rate / buffer size, and overload status pill.

---

## 3. Technical Architecture & Safety Requirements

1. **Single Coordinated RT Audio Graph (`apps/console/src/audio_io.rs`):**
   - One master `cpal` WASAPI/ASIO engine (`MAX_AUDIO_CHANNELS = 64`), zero heap allocations or mutex locks in the RT callback, lock-free `rtrb` ring buffers fanning out to Show Recorder, Broadcast/Stream, LTC, and UI metering.
2. **Multi-Bus `DECKS` IPC (`apps/decks` + `crates/combine-io`):**
   - Extend PCM tap transport so Console can ingest both the **DECKS Master Mix** and **individual Deck A–H audio streams** concurrently with ASIO/WASAPI hardware channels.
3. **Built-In Combine DSP + Windows VST3 Host:**
   - Reuse and modularize `combine-engine` DSP (`TwoTrackMasteringChain`, `RoomEqBank`, `FeedbackNotchDetector`, `TruePeakLimiterHelper`, `VoiceEnhanceStreamer`).
   - Add a Windows VST3 host (`C:\Program Files\Common Files\VST3` scanner, `IAudioProcessor` execution, native `IPlugView` floating HWND editors, state serialization into Console presets/snapshots, per-slot bypass, and `Gig Mode` lock preventing destructive VST load/unload or I/O changes mid-show).

---

## 4. Additional Requirements & Locked Solutions (2026-12-21, Round 2)

User expanded Console from pure live DJ/FOH mixing to unified system EQ, multi-room sync, call/streaming submixes, 24/7 LAN zones, and PA-processor + QR multi-stem assistive streaming:

1. **EQ Your Whole System (`System Loopback + Per-Bus Device EQ`):**
   - Locked `A1`: Support both **Whole-System WASAPI Loopback** (loopback-safe, excluding Console's own render path) AND **Windows Per-App Process Loopback** (`Game`, `Browser / Music`, `Discord` isolated on separate channels cable-free) alongside hardware `ASIO`/`WASAPI` and `DECKS`.
   - Each output bus / device strip (`Laptop Speakers`, `Studio Monitors`, `Bluetooth`, `PA`) carries independent EQ & level tailoring.
2. **Bluetooth + Wired in Sync (`0–1000 ms` Per-Bus Delay Alignment):**
   - Every bus and master strip exposes a real-time **Delay Alignment (`0–1000 ms`)** parameter so Bluetooth speakers (`~120–250 ms` wireless codec latency) and wired speakers / venue delay fills align sample-accurately without echo.
3. **Studio Mic for Calls (`CLAP + VST3` + Virtual Audio Cable):**
   - Locked `A2`: Support both **`.clap`** (`C:\Program Files\Common Files\CLAP`) and **`.vst3`** (`C:\Program Files\Common Files\VST3`) plugins in the Browser (`All | DSP | VST3 | CLAP | Scan`) and Device Rack, plus built-in VoiceEnhance/Dynamics.
   - Route any processed mic/submix bus directly to an installed Windows **virtual audio cable** (`VB-Cable / CABLE Input`, `VoiceMeeter`, or any detected virtual render endpoint) with built-in device detection and guided setup so Discord, Zoom, and OBS pick it up as a microphone.
4. **Streaming Submixes (`Clean Stream Bus != Headphone Monitor Mix`):**
   - Separate channels for Game, Music/DECKS, Voice/Mic (`ChannelSource::ProcessLoopback` / `SystemLoopback` / `DecksDeck` / `AsioMono`) routing cleanly to `Stream Out` (`VOIP / OBS / Broadcast`) while the operator monitors a tailored mix on `PA Main` / `CUE Headphones` (`PFL`/`AFL`).
5. **Bars, Cafés & Clubs (`Native Combine LAN Audio Zones`, 24/7):**
   - Locked `A3`: Build **native Combine Network Audio Zone TX/RX** into `apps/console` (`Console TX` -> lightweight mini-PC receiver mode `console.exe --zone-receiver` over LAN UDP/TCP). Every zone (`Bar`, `Terrace`, `Back Room`) has independent EQ, level, and `0–1000 ms` delay with 24/7 watchdog/auto-reconnect.
6. **Churches & Live Events (`Software PA Processor + QR Multi-Stem LAN Stream`):**
   - Built-in software PA processor eliminating external hardware processors: **Auto-EQ** (`RoomEqBank`), **4th-Order Linkwitz-Riley Crossover** (`PaCrossoverBank`, reusable via `combine_engine::isolator`), **Delay Alignment (`0–1000 ms`)**, and **Feedback Destroyer** (`FeedbackNotchBank`).
   - Locked `A4`: Any bus or stem set feeds an embedded **QR-Code Multi-Stem LAN Web Player** (`2–4` selectable elements per QR URL, e.g., `Mic / Speech`, `Music / Band`, `Translation`, `Ambience`) so visitors scan with phones/headphones and independently mute mic/speech, toggle translation, or lower music. Both Console UI and the mobile web player prominently display an upfront **Wi-Fi Latency Notice (`~150–400 ms` delay vs live PA)**.
7. **Unified UI (`Quick Mode Presets`, Locked `A5`):**
   - Preserve the unified Ableton-proportioned `Console Mix` workspace with top-bar **Quick Mode Presets** (`FOH / DECKS`, `System EQ + Stream`, `Bar / Multi-Zone LAN`, `Church / Live PA + QR`) that pre-configure starter strips, buses, delay/crossover cards, and QR/LAN zone targets in one click.

---

## 5. Phased Build Plan

- **Milestone 1 (UI & Channel Matrix — Complete & Verified):** Ableton-proportioned `Console Mix` view in `apps/console` with expandable channels, Snapshot strip, I/O selectors, Sends, long-throw faders/meters, dual `PA Main` & `Stream Master` strips, and Device Rack / Health toggle.
- **Milestone 2 (Unified Capabilities, DSP & Network Engines — In Progress):**
  - **2A (Real Engines & UI Controls):** Quick Mode Presets, CLAP + VST3 discovery/UI cards, `0–1000 ms` per-bus Delay Line (`bus_dsp.rs`), 4th-order LR Crossover (`bus_dsp.rs`), Virtual Cable + Bluetooth detection (`audio_io.rs`), Native LAN Zone TX/RX (`lan_zone.rs` + `--zone-receiver`), and QR Multi-Stem LAN Web Server (`qr_web_stream.rs` + Guest QR UI integration) with explicit Wi-Fi latency notice.
  - **2B (Full Live RT Mixing & WASAPI/Process Loopback):** Wire live per-channel gain/trim/pan/mute/solo/sends, WASAPI device & Windows per-app process loopback capture streams, multi-bus render sinks (BT/Virtual Cable/Speakers), and LUFS/True-Peak metering through the zero-alloc audio callback.
- **Milestone 3 (`DECKS` Multi-Bus Tap):** Extend `apps/decks` / `crates/combine-io` for simultaneous Master Mix + per-Deck A–H low-latency audio feeds alongside ASIO/WASAPI inputs.
- **Milestone 4 (Out-of-Process Native VST3 & CLAP Audio/GUI Execution):** Wire `combine-io::plugin_host` (`Vst3Host` / `ClapAdapter` + `Win32PluginHostWindow`) into Console insert slots with RT ring execution, state serialization, and `Gig Mode` live guardrails.
