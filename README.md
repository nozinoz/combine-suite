# Combine Suite

Private monorepo for the **Combine** desktop audio/DJ suite (~8 components + shared core crates + unified Package Manager).

## Structure

- `apps/` — Suite applications (`decks/`, `crate/`, `package-manager/`, and upcoming modules)
- `crates/` — Shared internal Rust crates (`combine-library`, `combine-query`, `combine-adapters`, `combine-wave`, `combine-ui`)
- `docs/` — Planning, `ROADMAP.md`, `BACKLOG*.md`, `ARCHITECTURE-platform.md`, and per-screen `specs/`
- `design/` — Local design canvases, Crate `reference-boards/`, and Traktor parity references
- `brand/` — Read-only logo, icon, and splash assets (`DECKS`, `Crate`, `Combine`)
- `tools/` — Build, capture, and release packaging helpers
- `.agents/` — Antigravity lifecycle hooks, skills, and audit workflows

## Build & Test Rules (Mini PC)

Every `cargo` invocation on the mini PC must run through the shared build-slot mutex wrapper:

```powershell
powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "<label>" -Run "<command>"
```

See [AGENTS.md](AGENTS.md) for non-negotiable safety, build, and planning rules.
