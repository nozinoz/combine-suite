<div align="center">
  <img src="brand/combine-mark.svg" alt="Combine Suite" width="96" height="96" />
 
# Combine Suite

**A lean, low-latency DJ performance, library, and FOH soundbooth suite in native Rust.**

[![Latest Release](https://img.shields.io/github/v/release/nozinoz/combine-suite?style=flat-square&label=Package%20Manager&color=f59e0b)](https://github.com/nozinoz/combine-suite/releases)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-0284c7?style=flat-square)](#quick-start-windows-10--11-64-bit)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Native%20Rust-ea580c?style=flat-square&logo=rust&logoColor=white)](#philosophy)
[![Security](https://img.shields.io/badge/Updates-Ed25519%20%26%20SHA--256-16a34a?style=flat-square)](#combine-package-manager-v035)

[Download Combine Package Manager](https://github.com/nozinoz/combine-suite/releases) · [What's in the Suite](#whats-in-the-suite) · [Quick Start](#quick-start-windows-10--11-64-bit) · [Product Showcase](#product-showcase) · [Philosophy](#philosophy) · [Changelog](CHANGELOG.md)

<br />

![DECKS 4-Deck Mixer](docs/assets/decks-mixer-4deck.png)

## Why Combine?

| **Zero Electron Bloat** | **Lock-Free Rust Audio** | **Non-Destructive Library** | **Modular & Standalone** |
| :--- | :--- | :--- | :--- |
| Native GPU-rendered UI with instant startup and minimal memory footprint. | Real-time DSP, Signalsmith keylock, and direct ASIO mixer routing. | Your original audio files are never modified; all edits live in `CrateLibrary`. | Run **DECKS**, **Crate**, or **Combine Console** standalone or synced together. |

---

## What's in the Suite

| App | What it does | Latest | Status |
| :--- | :--- | :---: | :---: |
| [**DECKS**](#decks-v203--4-deck-live-performance) | 4-deck DJ performance app with `combine-engine`, real-time stem separation, Signalsmith keylock, external ASIO mixer routing, native Crate SQLite loading, and live telemetry/PCM tap. | `v2.0.3` | Stable |
| [**Crate**](#crate-v048--library-prep--mashup-manager) | Standalone library, prep, gig-planning, export, and multi-lane Stem Mashup manager. Organizes your collection without ever modifying your original audio files. | `v0.4.8` | Active |
| [**Combine Console**](#combine-console-v030--foh-soundbooth--telemetry) | FOH soundbooth & telemetry companion: live 4–8 deck meters, LUFS loudness, 60s overload history, flight dumps, 24-bit WAV + `.cue` recording, TCP broadcast offload, and OSC/Art-Net lighting. | `v0.3.0` | Active |
| [**Combine Link**](#combine-link-v010--lan-sync--connectivity-bridge) | Connectivity & sync app carrying live audio streams, MIDI, telemetry/clock, LAN library/gig sync across rigs, and the **Combine Assist** bridge. | `v0.1.0` | Active |
| [**Combine Package Manager**](#combine-package-manager-v035) | Unified installer, Ed25519 manifest signing CLI, background updater, and launcher for every app in the Combine Suite. | `v0.3.5` | Stable |

> **Coming Soon to the Ecosystem:**
> * **Combine Assist** — Local MCP assistant for intelligent set prep and library workflows.
> * **Combine Kit** — Block contract, dev host, and DSP/UI test bench.
> * **Trellis** — Controller cue and lighting/show automation sequences.

---

## Quick Start (Windows 10 / 11 64-bit)

1. **Download Combine Package Manager** (`v0.3.5`) from [GitHub Releases](https://github.com/nozinoz/combine-suite/releases).
2. **Install the apps you need** — **DECKS**, **Crate**, **Combine Console**, and/or **Combine Link** — directly from the Package Manager dashboard *(all downloads are verified via SHA-256 and Ed25519 manifest signatures)*.
3. **Launch directly from Package Manager** — automatic background updates keep every module in sync.

---


## Product Showcase

### DECKS (`v2.0.3`) — 4-Deck Live Performance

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
