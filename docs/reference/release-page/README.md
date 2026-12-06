<p align="center">
  <img src="../../../brand/decks/decks-lockup-dark.png" alt="Combine Suite — DECKS" width="420">
</p>

# Combine Suite

> **Unified release hub for the Combine audio & DJ suite.**
> Download the **[Combine Package Manager](https://github.com/nozinoz/combine-suite/releases/latest)** to install, verify, and update every component from one place.

**[Download Combine Package Manager](https://github.com/nozinoz/combine-suite/releases/latest)** · Windows 10 / 11 (64-bit) · Offline-first · Free

---

## Suite Components

| Component | Role | Latest Tag |
| --- | --- | --- |
| **Combine Package Manager** | Unified installer, SHA-256 verifier & `manifest.json` updater | `package-manager-v0.1.0` |
| **DECKS** *(formerly Harvesta)* | Live 4-deck DJ performance, stems, mixer & ASIO engine | `decks-v1.2.0` |
| **Crate** | 100k-track library, pre-listen, gigs & export tool | `crate-v0.0.1` |
| **Combine Console** | Companion desk & live monitor *(planned)* | — |
| **Trellis** | Controller cue & automation sequences *(planned)* | — |
| **Combine Kit** | Block contract, dev host & test bench *(planned)* | — |
| **Combine Link** | System-tray connectivity app covering audio streams, MIDI, telemetry/clock, LAN library/gig sync, and **Combine Assist** *(planned)* | — |

---

## Why Package Manager First?

- **Single signed manifest (`manifest.json`)** — all component releases, SHA-256 digests, and `combine-api` compatibility checks live in one place.
- **Atomic install & rollback** — downloads are verified before staging, with automatic backup and rollback on failure.
- **Zero-account, offline-safe** — works with local cached manifests or direct GitHub Releases (`nozinoz/combine-suite`).
