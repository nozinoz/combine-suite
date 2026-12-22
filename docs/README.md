# Combine Suite — Documentation Index

Architecture, requirements, user guides, and archived planning/handoff records for the **Combine Suite** monorepo (`apps/*`, `crates/combine-*`).

- **Repository:** `nozinoz/combine-suite` (monorepo)
- **Releases:** `nozinoz/combine-suite-releases` (signed manifests & component archives)

## Current Shipped Versions *(per [CHANGELOG.md](../CHANGELOG.md))*

| Component | App Path | Current Version | Role |
|---|---|---:|---|
| **DECKS** | `apps/decks/` | `v2.3.1` | 4/8-deck live DJ performance, stems, ASIO, VST3/CLAP rack & SHM tap |
| **Combine Crate** | `apps/crate/` | `v0.7.1` | 100k-track library, forensics, stem mashups, gigs & export |
| **Combine Console** | `apps/console/` | `v0.7.1` | Session View FOH desk, loopback router, bus DSP, VST3/CLAP rack & broadcast |
| **Combine Package Manager** | `apps/package-manager/` | `v0.7.0` | Unified installer, Ed25519 signing, `.cdelta` rollback & diagnostics |
| **Combine Link** | `apps/combine-link/` | `v0.5.0` | LAN sync, Pro DJ Link, Stage Link clock/audio & Assist bridge |
| **Combine Assist** | `apps/assist/` | `v0.5.0` | Local MCP co-pilot (strictly read-only SQLite) |
| **Combine:Forage** *(was `Combine Synth`)* | `apps/synth/` | `v0.5.0` | Merging `Forage` (`V2-122`/`V2-097`) & `Synth`; transitioning to clean-room Maschine 3 parity ([CHARTER](../apps/synth/CHARTER.md)) |
| **Trellis** | `apps/trellis/` | `v0.5.0` | Controller cue & BeatTick automation studio |
| **Combine Kit** | `apps/kit/` | `v0.3.3` | Clean-room DSP, Stage Link & plugin verification bench |
| **Bloom (`V2-096`)** | — | *Parked* | Standalone synth + plugin workstation (parked per `2026-12-22` decision) |

## Key Documentation

- [Active Roadmap](ROADMAP.md) — reconciled suite baseline, `Combine:Forage` decisions (`2026-12-22`), and ordered execution plan.
- [Executable Operating Model](OPERATING-MODEL.md) — workspace concurrency, compute allocation, and build-slot rules.
- [User Guide](docs/USER-GUIDE.md) & [Any-Rig User Guide](docs/USER-GUIDE-any-rig.md) — setup and live-rig guidance.
- [Requirements](requirements/) — active feature specs (`console-live-sound-expansion.md`, `lan-device-sync.md`, `unified-deck-editor.md`).
- [Archive Index](archive/README.md) — dated Dec 2026 audit/baseline snapshots and links to historical handoff logs.
- [Nov 2026 Handoff Index](reference/handoff/README.md) — categorized index of preserved Nov 2026 session handoffs (`docs/reference/handoff/`).
