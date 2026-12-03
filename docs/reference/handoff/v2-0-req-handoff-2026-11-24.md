# V2.0 REQ: handoff before a context clear (24 Nov 2026)

Written by V2.0 REQ because the user asked to clear every Harvesta chat's context. Read this first after a clear. Everything here was true when written; check git and the notes before acting on it.

## 1. Role (since 23 Nov, via the Strategy chat)
- **Strategy chat** runs the show now: order of work, scope, release content, bench-gate timing, who builds what. It asks the user directly. Decisions go into `reference/requirements/ROADMAP.md` (planning repo).
- **V2.0 REQ (this chat)** curates `reference/requirements/BACKLOG-v2.md` and the suite specs/architecture only (ARCHITECTURE-platform.md, MODULES-v2.md, NAMES-v2.md, the `specs/` folder), at equal level with **V1+ REQ** (which curates `BACKLOG.md`). Report outcomes to Strategy; do not forward user questions — Strategy asks the user directly.
- Confirmed in ROADMAP.md commits `2aa83b1` / `466fc64` (23 Nov).

## 2. Open/in-flight on this chat's side
- **Stems engine bench** (HV-190 on BACKLOG.md, V1+ REQ's row, but the engine-choice decision itself is this chat's/suite-spec remit): see `reference/research/v2/izotope-photon.md` section "Status, 24 Nov" for the current state of the Ozone-vs-Instant bench (14/50 scored, 36 pending), the Photon-on-Yoga bench (blocked, Strategy says now unblocked — needs confirming), and the StemWave 33-model Carbon bench (parked by the user 23 Nov, not resumed).
- **Suite naming/vocabulary**: settled names (Combine, Crate, Kit/BLOOM/FORAGE etc.) are in `NAMES-v2.md` and the ROADMAP decisions register; nothing pending here that this chat knows of.
- **Decisions register**: this chat added the 23 Nov "Crate-priority / rekordbox-skin-dropped" row (commit `356e03a`). Keep appending user decisions relayed through this chat to that register if any still arrive here (should be rare now — Strategy is the hub).
- No open design/visual work: the LoopRecorder "deck layout" visual request (23 Nov) was dropped by the user; nothing to pick up.

## 3. What NOT to do
- Don't edit `BACKLOG.md` (V1+ REQ's) or decide bench-gate/release/priority/who-builds-what calls — that's Strategy's and V1+ REQ's.
- Don't answer or relay user questions directly; send findings/outcomes to Strategy (session id in Strategy's own handoff, `reference/handoff/strategy-chat-handoff-2026-11-24.md`, section 1) and let Strategy ask the user.

## 4. Where to look first after a clear
- `reference/handoff/strategy-chat-handoff-2026-11-24.md` — Strategy's own handoff (session roles, 1.1 status, Loop Deck/Pattern Deck in-build detail — mostly V1+ REQ/Packaging's remit but useful context).
- `reference/requirements/ROADMAP.md` — decisions register, read from the bottom up for the newest rows.
- `reference/requirements/BACKLOG-v2.md` and `NAMES-v2.md` / `ARCHITECTURE-platform.md` / `MODULES-v2.md` — this chat's own curated material.
