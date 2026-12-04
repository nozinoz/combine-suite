# Combine Suite — Executable Operating Model

## 1. Concurrency & Workspace Rule (Zero Collisions)

- **Never run multiple manual builder chats in the same `C:\Dev\Combine` working tree.** Sharing one `.git/index`, `Cargo.lock`, and `target/` across 3 chats causes broken builds and git races.
- **Run one of two modes:**
  1. **Single-Builder Mode (Default):** 1 Coordinator/Builder session in `C:\Dev\Combine` at a time.
  2. **Swarm Mode (Parallel):** 1 `/swarm` Coordinator spawning workers with `workspace: "share"` (isolated working copy per worker, merged to `main` and immediately `kill`ed).

## 2. Compute & Tool Allocation

| Workload | Where It Runs | Model / Tool |
|---|---|---|
| Local Rust/ASIO/egui/Tauri builds | Mini PC (`C:\Dev\Combine`) | Antigravity (`Medium`/`High`) via `with-build-slot.ps1` |
| Pure-Rust refactors, `clippy`, docs | GitHub Cloud VM | **Jules** (issues labeled `jules`) |
| Screenshot audits (`STATUS.md`) | Mini PC (`read_file` on PNGs) | `flash` / `flash_lite` subagents (`run_workflow`) |
| UI design & suite tokens | `design/` (`tokens.json` + `brand/combine-mark.svg`) | **Google Stitch** + SVG |
| Hardware & latency gates | Yoga (`nozzi@192.168.0.218`) | `--keylock-bench`, live **Xone:DB2 ASIO**, 100k-song Crate test |

## 3. Execution Order

1. **Package Manager (`apps/package-manager`):** Finish Tauri v2 shell + `manifest.json` updater.
2. **Crate (`apps/crate`):** Clear the 21 `FAIL` items + 93 unchecked items in `spec/HANDOFF.md`, then run 100k-song Yoga timing.
3. **DECKS (`apps/decks`):** Focus on `TA-01` (`DECKS` rename), live `cmd_ring` + 7 ms `GainRamp` wiring, and the close-not-exiting fix (`app.rs:3166`).
