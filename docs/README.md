# Combine Suite — Documentation Index

Architecture, requirements, user guides, and archived planning/handoff records for the **Combine Suite** monorepo (`apps/*`, `crates/combine-*`).

- **Repository:** `nozinoz/combine-suite` (monorepo)
- **Releases:** `nozinoz/combine-suite-releases` (signed manifests & component archives)

## Current Shipped Versions

| Component | App Path | Current Version | Role |
|---|---|---:|---|
| **DECKS** | `apps/decks/` | `v2.1.4` | 4/8-deck live DJ performance, stems, mixer & ASIO engine |
| **Combine Crate** | `apps/crate/` | `v0.5.4` | 100k-track library, forensics, stem mashups, gigs & export |
| **Combine Console** | `apps/console/` | `v0.5.2` | FOH workstation, Show Control, Show Recorder & broadcast |
| **Combine Package Manager** | `apps/package-manager/` | `v0.5.5` | Unified installer, delta updater, diagnostics & community hub |
| **Combine Link** | `apps/combine-link/` | `v0.3.2` | LAN sync, Pro DJ Link, Stage Link clock/audio & Assist bridge |
| **Combine Assist** | `apps/assist/` | `v0.3.1` | Local MCP co-pilot (strictly read-only SQLite) |
| **Combine Synth** | `apps/synth/` | `v0.3.1` | 16-pad Drum/Synth Groovebox & 16-step sequencer |
| **Trellis** | `apps/trellis/` | `v0.3.1` | Controller cue & BeatTick automation studio |
| **Combine Kit** | `apps/kit/` | `v0.3.1` | Clean-room DSP, Stage Link & plugin verification bench |

## Key Documentation

- [Executable Operating Model](OPERATING-MODEL.md) — workspace concurrency, compute allocation, and build-slot rules.
- [User Guide](docs/USER-GUIDE.md) & [Any-Rig User Guide](docs/USER-GUIDE-any-rig.md) — setup and live-rig guidance.
- [Requirements](requirements/) — active feature specs (`console-live-sound-expansion.md`, `lan-device-sync.md`, `unified-deck-editor.md`).
- [Archive Index](archive/README.md) — dated Dec 2026 audit/baseline snapshots and links to historical handoff logs.
- [Nov 2026 Handoff Index](reference/handoff/README.md) — categorized index of preserved Nov 2026 session handoffs (`docs/reference/handoff/`).
