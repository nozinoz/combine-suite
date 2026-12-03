# V2-S1a0: stage 1a slice 0 dry run, results

Run on 16 Nov 2026 by DEV5, in a SCRATCH worktree (`.claude/worktrees/s1a0-scratch`, detached from `origin/main` at bec203bf, version 0.5.0-rc.57), thrown away afterwards. Nothing merged, nothing under `app/` changed on any shared branch (in the scratch copy only `app/Cargo.toml` lost its patch and profile tables, `app/.cargo/config.toml` moved to the root, and one line in `app/src/main.rs` uses the new crates). Spec: specs/stage1a-plan.md, slice 1 ("slice 0" of the brief), with Q7 and R5.

## What was built

- Root `Cargo.toml`: `[workspace]`, `resolver = "3"` (edition 2024), members `app`, `crates/combine-api`, `crates/combine-engine`, `crates/combine-io`. The `[patch.crates-io] asio-sys` (path now `vendor/asio-sys`) and `[profile.dev]` / `[profile.dev.package."*"]` moved up from `app/Cargo.toml`.
- `.cargo/config.toml` at the root (git mv from `app/.cargo/`): the static libstdc++/libgcc/winpthread flags and `CXXSTDLIB = ""`, plus `[build] target-dir = "app/target"`.
- Three crates, edges `combine-api` <- `combine-engine` <- `combine-io` <- `harvesta_pro`; `combine-api` has two id types, a version constant and one unit test; the app really links the chain (`const _SLICE0 = combine_io::ENGINE_API;`).

## Answers

| Question | Answer |
|---|---|
| Q7: does `target-dir = "app/target"` in the root `.cargo/config.toml` work? | **Yes.** The exe is `app/target/debug/harvesta_pro.exe` as before (relative to the workspace root), so Packaging's three scripts need no change for the debug build. Not tried: `tools/release.ps1`, `tools/laptop-run.ps1` (release path). |
| Do the static-link flags still apply from the root config? | **Yes.** `objdump -p` of the exe lists no libstdc++, libgcc or winpthread DLL (only Windows system DLLs). |
| ASIO: does `build-asio.ps1` work from a workspace root? | **Yes.** `powershell tools\asio-probe\build-asio.ps1 build --features asio` run in the workspace root (no `-p` needed, the feature belongs to the one member that has it) finished in 4 m 36 s; the exe (650 MB debug) contains the ASIO symbols. `... build -p harvesta_pro --features asio` also works (a cached no-op the second time). Used the SDK at `C:\SDK\ASIOSDK` and the prebuilt `C:\SDK\asio_bindings.rs` (no LLVM on this machine). Not tested: the release build with ASIO, opening the DB2 through the new exe. |
| `--features stems` | **Builds** (2 m 43 s, `ort` with `load-dynamic`). |
| Do the tests still run from the workspace? | **Yes.** `cargo test --workspace`: 774 passed, 0 failed, 52 ignored in the app, 1 passed in `combine-api`. 551 s in all (392 s of tests). This includes the picture tests (no baseline changed). |

## Timings and sizes (this machine, debug profile `[optimized + debuginfo]`)

| Measure | Value |
|---|---|
| Clean `cargo build` (default features, everything incl. the dependencies at opt-level 3) | **6 m 23 s** |
| Incremental: one line changed in `app/src/main.rs` | 18 s |
| Incremental: one line changed in `combine-api` (the app relinks) | 10 s |
| `app/target` after the clean default build | **3.0 GB** (the exe alone is 644 MB) |
| after the `asio` build as well | about 4.8 GB |
| after the `stems` build as well | 6.7 GB |
| after `cargo test --workspace` as well | 8.2 GB |
| `--features asio` build, on top of the default one | 4 m 36 s |
| `--features stems` build, on top | 2 m 43 s |

## What broke

Nothing in the build. Things to know for the real slice 1:

1. The warnings of the app are unchanged (the same `unused import` and the `IsWindowVisible` / `PostMessageW` redeclared notes); the three new crates add none.
2. `[profile.dev.package."*"]` does not cover workspace members (as the plan says): `combine-*` build at the dev profile's `opt-level = 2`. Harmless while they are empty; when the engine moves into `combine-engine` it keeps today's `opt-level = 2`, the same as the app has now.
3. Each feature set (default, asio, stems) keeps its own dependency build in `app/target`; the target dir grows by about 1.8 GB per extra feature set (see above). Disk planning for the mini PC and the Yoga: allow 10 GB for a full developer target dir.
4. `cargo build --features asio` at a virtual-workspace root is accepted (cargo applies the feature to the member that defines it). With more than one member defining `asio` it would be ambiguous; slice 7 moves `asio` to `combine-io` and the app forwards it, so Packaging's command (`--features asio` from the root, or `-p harvesta_pro`) keeps working.
5. A stale test process from an earlier run holds the exe and makes the next link fail ("cannot open output file"): not new, but the push check should kill leftovers first.
6. Not done (slice 1 proper): the weld script, the push-check script, the `cargo tree` rule, the census; the release flow (`release.ps1`) and `laptop-run.ps1` against the new layout.

## Verdict

Slice 0 holds: the workspace shell, the static link, the target dir (Q7) and the ASIO and stems builds all work from the root with no change in behaviour (774 tests). The scratch worktree was deleted afterwards.
