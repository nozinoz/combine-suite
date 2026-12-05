<div align="center">
  <img src="brand/combine-mark.svg" alt="Combine Suite" width="96" height="96" />
  <h1>Combine Suite</h1>
  <p><strong>A lean, low-latency DJ performance and music library suite — built for live reliability.</strong></p>

  <p>
    <a href="https://github.com/nozinoz/combine-suite-releases/releases/tag/package-manager-v0.3.1"><strong>Download Combine Package Manager</strong></a>
    &nbsp;·&nbsp;
    <a href="#whats-in-the-suite">Apps</a>
    &nbsp;·&nbsp;
    <a href="#quick-start">Quick Start</a>
    &nbsp;·&nbsp;
    <a href="#safety--philosophy">Philosophy</a>
  </p>
</div>

---

## Quick Start

The easiest way to install, update, and launch **DECKS**, **Crate**, and **Combine Console** is through **Combine Package Manager**:

1. **Download** the latest **Combine Package Manager** from [GitHub Releases](https://github.com/nozinoz/combine-suite-releases/releases/tag/package-manager-v0.3.1).
2. **Install** **DECKS**, **Crate**, and/or **Combine Console** from the Package Manager dashboard (all downloads are verified with SHA-256).
3. **Launch** any app directly from Package Manager — updates are handled in-app.

---

## What's in the Suite

| App | What it does | Status |
|---|---|---|
| **DECKS** | 4-deck DJ performance app with real-time stem separation, Signalsmith keylock, external ASIO mixer routing, native Crate SQLite loading, and live telemetry. | `v1.5.1` |
| **Crate** | Standalone library, prep, gig-planning, export, and Mashup manager. Organizes your collection without ever modifying your original audio files. | `v0.4.1` |
| **Combine Console** | Watch-only (`Scope::Observe`) live telemetry, audio-callback overload history, and flight-dump monitor companion for DECKS. | `v0.2.0` |
| **Combine Package Manager** | Unified installer, Ed25519 manifest signing CLI, updater, and launcher for every app in the Combine Suite. | `v0.3.1` |

### Upcoming Modules
- **Trellis** — Controller cues and performance automation.
- **Combine AudioLink** — Multi-DJ, multi-laptop session sync.
- **Combine DevKit & Assist** — Plugin hosting (CLAP/VST3), scripting, and workflow tools.

---

## Product Showcase

### DECKS (`v1.5.1`) — 4-Deck Live Performance
- **Real-time stem separation:** Isolate vocals, drums, bass, and instruments on the fly with chunked stem decoding and thermal/CPU guards.
- **Signalsmith keylock & 60+ fps waveforms:** Native GPU-rendered waveforms and low-CPU pitch/time-stretching built for lean laptops.
- **External mixer & controller parity:** 8-channel ASIO routing (e.g., Allen & Heath Xone:DB2) and direct USB support for dual NI Kontrol X1 MK1s, plus generic MIDI and `.tsi` import.
- **Native Crate sync & live telemetry:** Read-only `combine_library` SQLite library reader and atomic live telemetry / glitch flight-dump emitter for Combine Console.
- **Loop Recorder & Preparation queue:** Capture live loops and prep tracks without interrupting playback.

### Crate (`v0.4.1`) — Library, Prep & Mashup Manager
- **Strictly read-only:** Organizes your collection in a dedicated `CrateLibrary` without ever modifying, moving, or deleting your original audio files.
- **Gig planning & export packs:** Build gig sets, verify missing files, and export self-contained packs.
- **Floating track editor & Mashup timeline:** Edit beat grids, cue points, loops, and tags, or sketch multi-lane mashups.
- **Performance-aware:** Heavy background jobs automatically pause when **DECKS** is running live.

### Combine Console (`v0.2.0`) — Watch-Only Telemetry Monitor
- **Strictly read-only (`Scope::Observe`):** Live 4-deck meters, master peak/limiter GR, 60s callback busy-ratio history, and overload flight-dump inspector without touching DECKS audio paths.

### System Requirements & Supported Hardware
- **OS:** Windows 10 / 11 (64-bit)
- **Audio:** ASIO-compatible interface (tested on Allen & Heath Xone:DB2, 48 kHz / 512 frames) or WASAPI
- **Controllers:** Native NI Kontrol X1 MK1 (direct USB), generic MIDI controllers, and `.tsi` mappings

---

## Safety & Philosophy

- **Your music files are strictly read-only:** Neither **DECKS** nor **Crate** ever moves, renames, retags, or deletes your original audio files.
- **Lean & native:** Written in Rust with native GPU rendering and lock-free real-time audio — no Electron bloat, no cloud lock-in.
- **One suite, independent apps:** Use **DECKS** or **Crate** standalone, or together through a shared library.

---

<details>
<summary><strong>For Developers & Contributors</strong></summary>

- `apps/` — Suite applications (`decks/`, `crate/`, `console/`, `package-manager/`)
- `crates/` — Shared Rust core (`combine-api`, `combine-engine`, `combine-io`, `combine-library`, `combine-wave`, `combine-ui`, `combine-query`, `combine-adapters`)
- `docs/` — Architecture, roadmaps, and specs
- `brand/` — Read-only logo, icon, and splash assets

All `cargo` commands on the build machine must run through `C:\HvCapture\tools\with-build-slot.ps1`. See [AGENTS.md](AGENTS.md) for workspace rules.

</details>
