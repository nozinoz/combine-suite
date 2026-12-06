# Combine Suite — Workspace Rules

This repository is the unified **Combine** monorepo (`apps/decks`, `apps/crate`, `apps/package-manager`, `crates/combine-*`, `docs/`, `design/`, `brand/`, `tools/`).

## 1. Hard Safety Rules

- **Dev & Test Safety for Music Files:** Automated tests and coding agents must never move, rename, edit, or delete live audio files (`.wav`, `.flac`, `.mp3`, etc.) or `_Serato_` folders — always use scratch copies. User-facing apps keep `art-cache` + DB edits as the non-destructive default, and any user-triggered tag/artwork write-back must use atomic temp-file write + verify.
- **Never touch `C:\CrateLibrary` in tests:** All Crate tests and screenshot runs must use a scratch copy of `.db` files.
- **Never run `--help` or `-h` on Harvesta/DECKS binaries:** Use `--build-info` only (`harvesta_pro.exe` / `decks.exe`).
- **`brand/` is read-only:** Never edit logo or brand source assets unless explicitly asked.
- **Never edit `C:\Claude\ArtCraft\Harvesta` (`v0.5`)** or old `wt-*` archive folders.

## 2. Build & Test Rules (Mini PC)

- **Build slot is mandatory:** Every `cargo` command (`build`, `test`, `check`, `clippy`, `run`, `bench`) must run through:
  ```powershell
  powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "<task>" -Run "<command>"
  ```
- **Do not run bare `cargo update`:** `Cargo.lock` pins toolchain-sensitive crates (`jobserver 0.1.32`).
- **One writer per crate/module:** Never assign two parallel agents or swarm workers to edit the same crate or file group simultaneously.

## 3. Naming & Compatibility

- **Harvesta → DECKS:** The Harvesta app is renamed **DECKS** going forward (`apps/decks/`). Keep `harvesta_pro` / XML export compatibility aliases where required by `TA-01` until explicitly retired.
- **Crate Disambiguation:** Always write **Combine Crate** (or capitalized **Crate**) for the `apps/crate/` app, **Rust package** (or `combine-*` package) for `crates/combine-*`, and **DJ crate** for track collections.

## 4. Planning, Quotes & Verification (`TA-17..TA-21`)

- **Quotes:** Put quotation marks *only* around the user's verbatim typed words, tagged with source file and date. Label paraphrases explicitly as summaries.
- **Status & Commits:** Never mark a spec row `PASS` or `DONE` without citing the verified commit hash and the observed screenshot or test output. Builders never grade their own `STATUS.md` rows.
