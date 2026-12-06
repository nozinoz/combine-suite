<div align="center">
  <img src="brand/combine-mark.svg" alt="Combine Suite" width="96" height="96" />
  <h1>Combine Suite</h1>
  <p><strong>A lean, low-latency DJ performance, library, and FOH soundbooth suite in native Rust.</strong></p>

  <p>
    <a href="https://github.com/nozinoz/combine-suite-releases/releases/tag/package-manager-v0.3.1"><strong>Download Combine Package Manager</strong></a>
    &nbsp;·&nbsp;
    <a href="#whats-in-the-suite">Apps</a>
    &nbsp;·&nbsp;
    <a href="#quick-start">Quick Start</a>
    &nbsp;·&nbsp;
    <a href="CHANGELOG.md">Changelog</a>
    &nbsp;·&nbsp;
    <a href="#safety--philosophy">Philosophy</a>
  </p>
</div>

---

## Quick Start (Windows 10 / 11 64-bit)

1. **Download** **Combine Package Manager** from [GitHub Releases](https://github.com/nozinoz/combine-suite-releases/releases/tag/package-manager-v0.3.4).
2. **Install** **DECKS**, **Crate**, and/or **Combine Console** from the Package Manager dashboard (all downloads are verified with SHA-256).
3. **Launch** any app directly from Package Manager — updates are handled in-app.

---

## What's in the Suite

| App | What it does | Latest |
|---|---|---|
| **DECKS** | 4-deck DJ performance app with `combine-engine`, real-time stem separation, Signalsmith keylock, external ASIO mixer routing, native Crate SQLite loading, and live telemetry/PCM tap. | `v2.0.0` |
| **Crate** | Standalone library, prep, gig-planning, export, and Mashup manager. Organizes your collection without ever modifying your original audio files. | `v0.4.1` |
| **Combine Console** | FOH soundbooth & telemetry companion: live 4–8 deck meters, `LUFS` loudness, 60s overload history, flight dumps, 24-bit WAV + `.cue` recording, TCP broadcast offload, and OSC/Art-Net lighting. | `v0.3.0` |
| **Combine Package Manager** | Unified installer, Ed25519 manifest signing CLI, updater, and launcher for every app in the Combine Suite. | `v0.3.1` |
| **Combine Link** | System-tray connectivity app covering audio streams, MIDI, telemetry/clock, LAN library/gig sync, and **Combine Assist**. *(planned)* | — |

---

## Product Showcase

### DECKS (`v2.0.0`) — 4-Deck Live Performance
![DECKS 4-Deck Mixer](docs/assets/decks-mixer-4deck.png)
- **Real-time stem separation:** Isolate vocals, drums, bass, and instruments on the fly with chunked stem decoding and thermal/CPU guards.
- **Signalsmith keylock & 60+ fps waveforms:** Native GPU-rendered waveforms and low-CPU pitch/time-stretching built for lean laptops.
- **External mixer & controller parity:** 8-channel ASIO routing (e.g., Allen & Heath Xone:DB2) and direct USB support for dual NI Kontrol X1 MK1s, plus generic MIDI and `.tsi` import.
- **Native Crate sync & live telemetry:** Read-only `combine_library` SQLite library reader and named-pipe JSON-RPC 2.0 + PCM tap emitter for Combine Console.

### Combine Console (`v0.3.0`) — FOH Soundbooth & Telemetry
![Combine Console](docs/assets/console-main.png)
- **Stage 2 Watch-Only + FOH Control:** Live 4–8 deck strips, master peak/limiter GR, `LUFS` loudness, Ableton Link status, 60s callback busy-ratio history, and overload flight-dump inspector.
- **FOH Recording & Broadcast:** Consumes live PCM frames from `\\.\pipe\combine-pcm-tap` for 24-bit WAV + `.cue` recording and out-of-process TCP broadcast offload.
- **Lighting & Show Sync:** Non-RT **OSC** and **Art-Net DMX** output synced to master BPM and beat/bar events.

### Crate — Library, Prep & Mashup Manager
![Combine Crate Mashup](docs/assets/crate-mashup.png)
- **Organise:** Organizes your collection in a dedicated `CrateLibrary`. This is where you go to find, curate, fix, and 'sort' your music.
- **Gig planning & export packs:** Build gig sets, verify missing files, and export self-contained packs.
- **Floating track editor & Mashup timeline:** Edit beat grids, cue points, loops, and tags, or sketch multi-lane mashups.
- **Import and Export** youre content or your library anyway you want it. 
   - you can import anything, edit the file, convert it and make it ready for export.
   - you can export to anywhere either locally to 'Decks', pioneers record box or USB, serato, traktor. You can dump it to to a folder on this PC, on a USB or directly to another 'synced' computer running the Combine suit ( this needs the 'Combine Link' app ) 
  

### Combine Package Manager (`v0.3.1`)
![Combine Package Manager](docs/assets/pkg-mgr.png)

### Combine Link *(planned)* — System-Tray Connectivity App
- **System-tray connectivity:** Lightweight system-tray app that keeps devices discoverable and connected even when **DECKS** or **Crate** is closed.
- **Audio, MIDI & telemetry/clock:** Carries live audio streams, MIDI, and telemetry/clock across connected devices.
- **LAN library & gig sync:** Discovers paired Combine devices on the local network to push whole libraries, playlists, DJ crates, and gigs with interactive receiver confirmation.
- **Combine Assist:** Built into **Combine Link** as an integrated element alongside LAN library/gig sync, audio streams, MIDI, and telemetry/clock.

---

## Philosophy

- **Freedom:** Your music files are yours: do with them what you will, this suite unlocks features from everywhere under one suite
- **Lean & native:** Written in Rust with native GPU rendering and lock-free real-time audio — no Electron bloat, no cloud lock-in.
- **One suite, independent apps:** Use **DECKS**, **Crate**, or **Combine Console** standalone or together.
- **simplicity:** install, uninstall, update and access the suite of apps from one location

---

<details>
<summary><strong>For Developers & Contributors</strong></summary>

- `apps/` — Suite applications (`decks/`, `crate/`, `console/`, `package-manager/`)
- `crates/` — Shared Rust core (`combine-api`, `combine-engine`, `combine-io`, `combine-library`, `combine-wave`, `combine-ui`, `combine-query`, `combine-adapters`)
- `docs/` — Architecture, roadmaps, and specs
- `brand/` — Read-only logo, icon, and splash assets

Build workspace crates with standard Cargo:
```powershell
cargo test -p combine-api -p combine-engine -p combine-console -p combine-package-manager
```
See [AGENTS.md](AGENTS.md) for build-slot and workspace safety rules.

</details>
