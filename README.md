<div align="center">
  <img src="brand/combine-mark.svg" alt="Combine Suite" width="96" height="96" />
  <h1>Combine Suite</h1>
  <p><strong>A lean, low-latency DJ performance and music library suite — built for live reliability.</strong></p>

  <p>
    <a href="https://github.com/nozinoz/combine-suite/releases"><strong>Download Combine Package Manager</strong></a>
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

The easiest way to install, update, and launch **DECKS** and **Crate** is through **Combine Package Manager**:

1. **Download** the latest **Combine Package Manager** from [GitHub Releases](https://github.com/nozinoz/combine-suite/releases).
2. **Install** **DECKS** and/or **Crate** from the Package Manager dashboard (all downloads are verified with SHA-256).
3. **Launch** either app directly from Package Manager — updates are handled in-app.

---

## What's in the Suite

| App | What it does | Status |
|---|---|---|
| **DECKS** | 4-deck DJ performance app with real-time stem separation, Signalsmith keylock, external ASIO mixer routing, and native controller support. | `v1.2.0` |
| **Crate** | Standalone library, prep, gig-planning, export, and Mashup manager. Organizes your collection without ever modifying your original audio files. | `v0.0.1` |
| **Combine Package Manager** | Unified installer, updater, and launcher for every app in the Combine Suite. | `v0.1.0` |

### Upcoming Modules
- **Combine Console** — Dedicated monitoring & telemetry companion.
- **Trellis** — Controller cues and performance automation.
- **Combine AudioLink** — Multi-DJ, multi-laptop session sync.
- **Combine DevKit & Assist** — Plugin hosting (CLAP/VST3), scripting, and workflow tools.

---

## Safety & Philosophy

- **Your music files are strictly read-only:** Neither **DECKS** nor **Crate** ever moves, renames, retags, or deletes your original audio files.
- **Lean & native:** Written in Rust with native GPU rendering and lock-free real-time audio — no Electron bloat, no cloud lock-in.
- **One suite, independent apps:** Use **DECKS** or **Crate** standalone, or together through a shared library.

---

<details>
<summary><strong>For Developers & Contributors</strong></summary>

- `apps/` — Suite applications (`decks/`, `crate/`, `package-manager/`)
- `crates/` — Shared Rust core (`combine-api`, `combine-engine`, `combine-io`, `combine-library`, `combine-wave`, `combine-ui`, `combine-query`, `combine-adapters`)
- `docs/` — Architecture, roadmaps, and specs
- `brand/` — Read-only logo, icon, and splash assets

All `cargo` commands on the build machine must run through `C:\HvCapture\tools\with-build-slot.ps1`. See [AGENTS.md](AGENTS.md) for workspace rules.

</details>
