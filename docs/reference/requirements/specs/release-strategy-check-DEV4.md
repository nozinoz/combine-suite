# release-strategy.md checked against tools/release.ps1 and app/src/update.rs (DEV4, 16 Nov 2026, paper review, no code changed)

Read: origin/main `tools/release.ps1` (178 lines), `app/src/update.rs` (597 lines), the update UI in `app.rs` (update_banner, update_controls, install_update). Draft: v0.5 `specs/release-strategy.md`.

## A. What is right in the draft
- Source private, binaries in the public `nozinoz/harvesta-releases` (default `-ReleasesRepo`), assets Setup exe + exe + `harvesta-latest.txt`.
- SHA-256 and size are checked on every download, and again on the staged file at the next start (`staged()` re-hashes).
- The reminder and "Install and restart" are blocked while a deck plays (`any_playing`); Later, Install, Install at next start exist.
- `-DryRun` builds and writes the manifest without tag or release; the clean-tree and new-tag checks exist.

## B. Corrections to the draft
1. **Tags.** release.ps1 builds the tag as `v` + version with a trailing `.0` removed: 1.0.0 -> `v1.0`, 1.0.1 -> `v1.0.1`, 1.1.0 -> `v1.1`, 1.10.0 -> `v1.10`. The draft's `v1.1.0-preview.N` does not fit; the CHANGELOG section must be headed `## <tag>`.
2. **Pre-releases are not supported anywhere.** (a) release.ps1 reads the version with `^version = "\d+\.\d+\.\d+"`, so `1.1.0-preview.1` in Cargo.toml stops it ("No version"); (b) `parse_version` in update.rs does `parse::<u32>` per part, so `1.1.0-preview.1` -> None, and `Manifest::parse` rejects it ("the release has no version"); (c) the updater reads `releases/latest/download/harvesta-latest.txt`, and GitHub's "latest" never includes pre-releases, so a Preview manifest attached to a pre-release is invisible to it.
3. **"The updater keeps the previous version's installer" is not true today.** `swap()` renames the running exe to `harvesta_pro.old.exe`; `at_startup()` deletes it (tries for a minute); `clear_staged()` deletes the downloaded new exe after install. Only a failed copy restores the old exe. There is no way back to the previous version.
4. **"The Test channel is never offered by the updater" is not true today.** There is no channel in the updater. Every release build (the rc builds on the Yoga included) checks the public `latest` 15 s after start and every 4 h; the day v1.0 is published, every rc test build (version 0.5.0) will download it in the background during soaks and test chains, and with "Install automatically" on it swaps itself in at the next start. (Debug builds do not check unless HARVESTA_UPDATE_URL is set.)
5. **"Gig mode blocks updates entirely" has nothing behind it.** The only guards are: the banner and the Install button are off while a deck plays. Checking and downloading are not gated at all (they run in a background thread during a set: network, disk, hashing), and `at_startup()` with "Install automatically" swaps and relaunches with no condition. There is no Gig-mode flag in update.rs.
6. **"The installer bundles the model" has no mechanism.** The Setup exe is the program exe renamed (release.ps1 copies the same bytes; install.rs treats the name as the cue). release.ps1 refuses any `.onnx/.ort/.th/onnxruntime/openvino/msvcp140...` file in the upload or git and refuses an exe over 100 MB (written for HV-081's private-use rule). No code downloads a model or checks one by hash; models are found in `%APPDATA%\Harvesta\models` (stems.rs `models_dir()`). The "separate hash-checked asset" idea is therefore a new path, and the 1.0 plan (model in the installer) needs a new installer form plus a deliberate change of those guards by their owner.
7. **"Build features verified by the feature guard" is only half there.** release.ps1 builds with `--features asio,stems`, but nothing checks the exe afterwards, and `-Exe` publishes any exe you hand it. The guard that exists is the start-up log line and the About box line. A release built without stems could still go out.
8. **The manifest format** is `key=value` lines: version, tag, url, sha256, size, date, commit, then one `notes=` per bullet; update.rs reads version/tag/url/sha256/size/date/notes (ignores commit and anything unknown), limit 64 KB. It describes ONE exe. No channel, no min-version, no list of assets, no model entry.
9. **`releases/latest` is the newest non-pre-release by date, not by version.** If 1.0.2 is published after 1.1.0, `latest` is 1.0.2: 1.0.1 users are offered 1.0.2, never 1.1.0. Fine for one stable line, wrong once two lines are live. Per-channel manifests on a fixed tag avoid it.

## C. Gaps, with the change and a rough size
| # | Gap | Change | Size |
|---|---|---|---|
| 1 | Pre-release versions (B2a, B2b) | `parse_version`: accept `-preview.N` / `-rc.N` as a suffix that sorts below the same x.y.z (and compare preview.N numerically); release.ps1: version regex with optional suffix, tag = `v` + version (suffix kept), `gh release create --prerelease` | S |
| 2 | A Preview feed the updater can see (B2c) | A permanent release (tag `channels`) holding `harvesta-stable.txt` and `harvesta-preview.txt`, replaced with `gh release upload --clobber` each time; updater URL per channel (`.../releases/download/channels/harvesta-<channel>.txt`); Preferences > Updates choice Stable / Preview, saved | S to M |
| 3 | Test builds must not update (B4) | A `channel=test` build or setting that turns the checker off (the rc builds set it); keep HARVESTA_UPDATE_URL for tests | S |
| 4 | Gig / playing guards (B5) | One predicate `updates_allowed(gig, playing)`: no check, no download, no auto-swap at start while Gig (or DJ power mode) is on; the banner rule stays; test that `at_startup` with auto-install does nothing in Gig. The Gig-mode flag itself must exist first | S |
| 5 | Rollback (B3) | Keep the previous exe and its manifest in `%LOCALAPPDATA%\Harvesta\previous\` (do not delete `.old.exe` at start; copy it there); Preferences > Updates "Go back to <ver>" does `swap` with it; after a rollback pause auto-update for that version (a "skip this version" setting) so it is not offered again at once | M |
| 6 | Model as its own asset (B6) | Manifest gets `model_url`, `model_sha256`, `model_size`; updater downloads to `models\` by the same streaming + hash path only when the hash differs; Setup needs a way to carry or fetch the model (new installer form) | M to L; the release.ps1 model guards and the 100 MB limit are changed by their owner on the user's decision |
| 7 | Feature check after build (B7) | release.ps1 runs the built exe with a `--build-info` flag (new, prints `asio=on stems=on`) and refuses a mismatch; also for `-Exe` | S |
| 8 | Manifest has one exe (B8) | Add `min_version` (a client older than this must go through the previous stable first) and `channel=`; both optional, ignored by old clients | S |
| 9 | Updater trusts any URL in the manifest | Accept only `https://github.com/nozinoz/harvesta-releases/releases/download/` URLs (hardening; manifest comes over TLS from the fixed URL, the hash is checked) | S |
| 10 | Signing | `tools/sign-exe.ps1` is hooked in before the hash is written, `HARVESTA_SIGN_REQUIRED=1` refuses unsigned; the draft's "unsigned for now" matches. The update path does not verify a signature (only the hash) | none now |

## D. Order for the first releases
1. v1.0.0 on Stable needs none of C1 to C9 except C3 (so rc test builds do not update themselves) and, for the 1.0 bar, C7 (cheap insurance against a build without stems) and C4 as far as "no auto-swap in Gig".
2. Rollback (C5) and the model asset (C6) are 1.0.1 as the draft says; the Preview channel (C1, C2) before the first 1.1 preview.
3. Packaging's release step stays the same: dry run, clean install and update test from the previous stable (the update test is what finds B3 and B4), then the user's OK.
