# App managers: what to copy and what to avoid

Research date: 2026-11-13. Method: web search plus page fetches. Many vendor pages (Adobe help, NI support) returned only search snippets or blocked fetches.

**Validated 2026-11-13 by an independent checker.** See section 9 "Validation pass (2026-11-13)". Body text below was corrected where a source showed it wrong. Lines changed by the validation pass carry the marker [V: ...]. The original wording of every corrected claim is kept in the section 9 table. Several vendor sites (Adobe help, NI support, Plugin Alliance support, JetBrains blog) refused direct fetches (HTTP 403) in the validation pass too; for those, "confirmed" means confirmed from the official page text shown in search results, and the table says so.

Tags used below:

- [P] = read from a primary source (vendor doc, vendor repo, vendor blog) in this research.
- [S] = secondary source (forum post, review, third-party blog). Treat as unverified.
- [U] = unverified. From memory or inferred. Check before relying on it.

## Summary (10 lines)

1. The best-liked managers (JetBrains Toolbox, Steam) keep previous versions on disk and make rollback one click. Copy that. [P]
2. The most-complained managers (Adobe CC, NI Native Access, Epic launcher) run background services or web-view shells that use CPU and memory when idle. Avoid that. [P/S]
3. NI Native Access 2 depends on a background service (NTKDaemon) that often fails to start on Windows. [V: NI's own support pages name NTKDaemonService and give steps to start it, so the service is vendor-confirmed; the failure rate is forum-only] NI says it needs internet to install, activate and update. [P, NI FAQ]
4. Waves Central and Plugin Alliance Installation Manager both export an offline installer from an online PC. This is the best offline model found. [P]
5. ArtCraft's launcher is public: native Rust (egui), no web view, MIT OR Apache-2.0 (two licence files), checks GitHub releases, verifies the release SHA256SUMS.txt before install, tray icon. Its own README calls it early alpha. [P] [V: the earlier "SHA-256 only, no manifest" was wrong. It also fetches an Ed25519-signed catalogue (single pinned key, signed cache, bundled fallback, no freshness counter), and its releases ship detached GPG signatures. A downgrade path exists for all-users installs. It had a 2026-10 antivirus incident caused by hidden elevated PowerShell. Latest release v0.19.2 (2026-11-12).]
6. Steam splits files into ~1 MB chunks and sends only changed chunks, builds new files beside old and then swaps. Good model for per-module delta. [P]
7. Tauri's updater uses a mandatory signature (minisign format, verified with the `minisign-verify` crate) on a static JSON manifest and ships only full bundles. WinSparkle uses Ed25519; delta support for it is still unverified. Velopack has zstd per-file delta packages, an official Rust crate (MIT) and Authenticode signing hooks, but installs into one `current` folder, not side by side. [P] [V: all confirmed from docs and repos]
8. Recommended design: tiny native Rust exe, no service, a signed JSON catalogue, content-addressed module packages (zstd, chunk or file-level delta), Ed25519 (minisign format) signatures, versions kept side by side with a "current" pointer, and a lock file the main app and manager both check.
9. Authenticode on the manager exe is worth more than first thought. [V: Mark-of-the-Web only reaches browser downloads and similar Internet-zone files, so SmartScreen alone is a weak reason. But Defender has an attack-surface-reduction rule that blocks unsigned processes run from USB, and a rule that blocks executables with no reputation. ArtCraft's launcher lost files to a behavioural antivirus hit in 2026-10. Test the unsigned build with those rules on before deciding.] Use your own Ed25519 for catalogue and packages, because it works offline and needs no certificate chain.
10. Biggest open risks: gig-lock enforcement is a convention not a security boundary, delta format choice, and how modules share dependencies (needs a small compatibility field).

## 1. Product notes

### 1.1 Adobe Creative Cloud desktop app

- Architecture: native shell plus web-view UI (CEF). Several background processes (Desktop Service, CEF Helper, IPC Broker, CoreSync, CCXProcess) are seen in user reports. [S] Adobe's own help page says CoreSync should not use CPU when idle. [P-snippet]
- Install/update: apps install from the Creative Cloud app. Updates are per app. Auto-update is a setting. [P-snippet]
- Rollback: Manage > Other Versions installs earlier major versions. By default the previous version is removed on update. To keep it, turn on auto-updates and untick "Remove previous versions". [P-snippet: helpx.adobe.com install-previous-version]
- Rollback gaps: users report "Other Versions" missing for some apps and not offered for trials. [S]
- Enterprise/offline: Admin Console builds "self-service" or "managed" packages. Creative Cloud Packager is no longer developed. Internal update server via Remote Update Manager. [P-snippet] I could not confirm a true air-gapped flow. [U]
- Update controls: an admin-prefs file can disable auto-updates, but admins report it was overwritten on first launch and a blocking "Update" dialog still appears. Packages that include the desktop app may not honour the setting. [S] [V: official controls are Admin Console self-service policies (the user sees the Auto-update toggle only if the admin enables "Automatically update all applications"; "Enforce auto-update"; a "Restricted" policy that disables the Apps panel) and a package option "Disable auto-update for end-users". Per-user: Advanced options, including "Remove older versions", appear only when Auto-update is on. Adobe says turning off the launch-at-login items breaks apps and sync; supported way to stop it is to quit the app each session. [P-search-text of helpx.adobe.com; direct fetch 403]]
- Sign-in: Adobe ID required. [U, well known but not fetched]
- Components vs whole apps: plugins/extensions are separate items; I did not research the plugin manager in depth. [U]
- Footprint: one forum thread complains of "13 background processes, 360 MB". [S]
- Top complaints: idle CPU/memory from helpers, update prompts that cannot be dismissed, unreliable update suppression, missing older versions. [S]

### 1.2 Native Instruments Native Access 2

- Architecture: a desktop app plus a background service, NTKDaemon, that runs installs and downloads. [S] I could not confirm which UI toolkit it uses (the "Dev Talks" article body did not load). [U] [V: NI support articles confirm a Windows service "NTKDaemonService" (start it from services.msc; or run the standalone NTKDaemon installer) and, on macOS, Full Disk Access for NTKDaemon. What the service does is not stated by NI. UI toolkit still unverified after a second try.]
- Offline: NI FAQ says it needs internet to install, activate and update. Once activated, products can run offline. Offline activation was discontinued in 2017. NI publishes a guide to relay a phone hotspot to an offline PC. [P, NI FAQ and offline-activation article read in the validation pass] [V: on Windows only one Native Access version can be installed at a time; on Mac, versions 1 and 2 can coexist.]
- Locations: separate Downloads and Content locations in Preferences. Same folder for both can cause failed installs. Changes apply only to future installs. Network drives not supported (community answer). Long Windows paths can stall installs. [P-snippet / S]
- Updates and components: per product, shown in a list. Dependency handling not confirmed. [U]
- Sign-in: NI account required. [P-snippet, implied by activation]
- Complaints: "NTKDaemon service could not be started" on Windows 11, "dependency installation taking longer than normal", Native Access asking to install things on every launch, ignored new paths, downloads shown as done but not. Some users fall back to Native Access 1. [S]
- What NI changed: I did not verify. [U]

### 1.3 ArtCraft launcher (getartcraft.com, github.com/storytold)

All of this comes from the public repo and site. Little else is public.

- Architecture: native Rust, "native egui, no Electron, no web view". A WebAssembly web build lists the same catalogue. Tray or menu-bar icon. [P: github.com/storytold/craft-launcher README]
- Version: [V: latest GitHub release is v0.19.2, published 2026-11-12 (v0.19.1 was published about 1 hour earlier); the site's download button points at v0.19.2. The README uses a placeholder version. The "v0.2.1" search result was stale.] [P]
- Catalogue: the README says it lists the suite's apps and checks each app's GitHub releases. [V: wrong that no manifest is described. `docs/hosted-catalog.md` in the repo describes a bundled `catalog.toml` plus a hosted `launcher-catalog.toml` from getartcraft.com. Each has a `.sig` file holding a base64 64-byte Ed25519 signature, verified against one pinned public key before parsing. The private key lives only in the website's build secrets. Limits: 1 MiB, 64 hosted apps. The verified catalogue is cached and re-verified on every read; on failure it falls back to the last verified cache, then the bundled list. The doc itself notes the signature proves content but not freshness (no expiry, no sequence counter). The catalogue only carries display data and which official apps exist; it does not carry binary hashes.] [P]
- Download and verify: installs check the release's SHA256SUMS.txt. Self-update downloads, verifies, replaces the copy and restarts. A running app is never replaced. [V: each release also has detached GPG signatures (`.asc`) on every installer, on SHA256SUMS.txt (`SHA256SUMS.txt.asc`) and a `release-signing-key.asc`; Linux images have `.sig`. Whether the launcher itself checks those signatures is not stated anywhere I found. Behaviour on mismatch not stated.] [P]
- Signing: macOS DMG signed and notarised (README, not rechecked). Windows code-signing of the launcher not confirmed (the incident doc speaks of "the signed launcher" without detail). [U]
- Install locations: Windows MSI or portable zip, x64 and arm64 builds exist. [V: Program Files path not rechecked.] [P]
- Mirror: env var `ARTCRAFT_LAUNCHER_DOWNLOAD_BASE` makes it ask only the mirror, never GitHub. [V: README says this applies when the value is a loopback address.] A developer feature, not an offline mode. [P]
- Not stated in the README: offline mode, rollback, version pinning, auto-start, release channels. [P: absent] [V: but the incident doc (`docs/incident-2026-10-windows-antivirus.md`) mentions "all-users downgrades", so some downgrade path exists in code for all-users MSI installs. Not documented for users.]
- Incident (new, [V]): since v0.10.0 (2026-10-29) "Update all" for two or more all-users apps ran installers through a hidden, elevated PowerShell script. Users reported antivirus flags; Kaspersky removed the launcher and shortcuts. The team suspects the hidden, elevated, encoded PowerShell triggered behavioural detection (not reproduced). Fix: back to one visible `msiexec` prompt per app; v0.11.0 revoked. Lesson for us: no hidden elevated scripts, one visible prompt per action, test with behavioural AV on. Our per-user, no-admin design avoids the whole class. [P]
- Licence: MIT OR Apache-2.0 for code (files `LICENSE-MIT` and `LICENSE-APACHE` both present; GitHub's widget shows only Apache-2.0). Name and logo are trademarks. [P]
- Sign-in: the site says "no subscription required"; account use is not stated. [P]
- Status: README says "early alpha". GitHub reports 780 open issues plus PRs combined (matches 550 + 230). Last push 2026-11-12, so it is very active. [P]
- Lesson: same philosophy as our brief (small, native, Rust). [V: it is more than a thin GitHub-release browser: it has a signed catalogue with offline fallback. Its gaps are the same ones we plan to fix: no freshness counter, no documented rollback or pin, no signature check on binaries beyond checksums (GPG files exist but their use is unconfirmed), and no offline bundle.]

### 1.4 JetBrains Toolbox App

- Per-tool installs with a per-tool channel. Keeps the previous version of each tool for instant rollback by default; a toggle removes them to save space. [P: jetbrains.com/help/toolbox-app FAQ]
- Install location is settable. Windows default for IDEs: `%LocalAppData%\Programs`. Settings file `%LOCALAPPDATA%\JetBrains\Toolbox\.settings.json` with network timeout keys. [P]
- Cleanup screens show leftover directories and download cache sizes, deletable per tool. [P]
- Downloads verified to come from downloads.jetbrains.com over HTTPS. Whether files are also signature-checked: not stated. [P / U]
- Auto-update: global "update all tools automatically" in settings per the 2026.2 IDE docs (search snippet); older sources say default off. I could not confirm the current default. [S/U] [V: still unconfirmed. JetBrains IDE help pages confirm the toggle exists under Settings > Tools and that disabling it means clicking Update per instance. A 2017 blog (Toolbox 1.5) said default off. Per-instance update policy also exists. The Toolbox self-update is a separate setting.]
- 2.1 release note: previous versions cleaned up after three days by default (snippet). [S-snippet] [V: still unverified; the blog page refused fetch (403). The FAQ says previous versions are kept "by design" and can be removed in Settings > Tools.]
- Offline: FAQ does not cover it. [P: absent]
- Complaints: forum threads about "wants to update but is latest, every update fails". [S] Otherwise widely praised, but I did not find a systematic review. [U]

### 1.5 Steam (as a model)

- Depots hold content. Each build has a BuildID, each depot version a 64-bit manifest ID. Branches (betas) with optional keys. `SetLive` puts a build on a branch. [P: partner.steamgames.com uploading docs]
- Delta: files split into ~1 MB chunks, each compressed and encrypted. Only new or changed chunks are uploaded and downloaded. Layouts that shift bytes (offset tables in packs) make large patches. [P]
- Client: builds new files beside old, then deletes old and moves new in. Content stays available offline after update download begins. [P] [V: confirmed from the same page. It says this commit step can be slow for large pack files because the full new file is built. The page describes the patching as "based on binary deltas".]
- Offline mode, user-side pin of a version: not researched. [U] [V: Steam support has an Offline Mode article (play without reconnecting, useful to avoid updates for single-player games). User-side version pin still unverified.]
- Footprint: Steam is a large CEF client. [U]

### 1.6 Arturia Software Center (ASC)

- Offline: ASC has an Offline Activation button; an activation file moves by storage device. You must stay logged in (offline mode) on the offline PC. This covers licence activation, not installer download. [P-snippet: support.arturia.com]
- Other facts (tech, daemon, complaints): one KVR thread says some VSTs do not install from ASC. [S] Rest unverified. [U]
- [V: offline activation flow confirmed from Arturia support: on the offline PC the ASC saves a request file (.ascr); upload it on an online PC; an authorised file (.ascl) is emailed to the account; load it in the ASC. You must stay logged in in offline mode. Licence only, not installer download. Arturia also has a "communication issues with servers" article; its advice is a clean uninstall.]

### 1.7 iZotope Product Portal

- Download app that manages iZotope products. Authorisation can be online, offline (challenge-response file from your account) or USB. [P-snippet: support.izotope.com] [V: corrected. Offline authorisation is challenge-and-response: the product shows a challenge code, you send it to iZotope Customer Support, they return an authorisation file. It is not generated from your account by yourself. Also, Product Portal can no longer authorise or download subscription products; Native Access does that. Standalone installers can be downloaded from the account page ("Install without Product Portal").]
- Now sits in the NI/Plugin Boutique support world, which confirms install via the Portal. [S]
- Architecture, update controls, complaints: not found. [U]

### 1.8 Waves Central

- Offline installer: on an online PC, Offline Installer page > Create > pick target OS > choose destination. On the offline PC, install Waves Central from the folder, open `install.cen`, pick products, Install. Sample libraries not included. One user said creation of ~10 plugins took 8 to 9 minutes. [P-snippet + S: waves.com support] [V: steps confirmed from the full Waves page. Extra facts: licences are not in the installer; activate them to a USB drive first and keep it connected; V14 and later run in demo mode without a licence; older V9-V13 need one. The 8 to 9 minutes figure is still forum-only.]
- Rest (tech, daemon, complaints): not researched. [U]

### 1.9 Universal Audio UA Connect

- Found only a UA support article about macOS "system cleaner" tools disabling a helper UA Connect needs. That implies a privileged helper on macOS. [P-snippet, inference U]
- Offline install: nothing found. [U] [V: UA help says an internet connection is needed at first to download UA Connect, sign in and install products. UAD installers can also be downloaded from the UAD Software Archives on another PC (suggested, not stated as an offline flow). Offline authorisation exists via a copied link file and an `auth.uad2` file for UAD-2 hardware, and native plug-in licences can be authorised to the machine or an iLok; Spark subscriptions need iLok cloud/USB. The "privileged helper" inference is still unverified.]

### 1.10 Plugin Alliance Installation Manager

- Offline export: on an online PC, Download/Export in the sidebar, choose Mac, Win 64 or Win 32. Move by removable drive, also copy the manager itself. On the offline PC, put the manager in Program Files or Applications, run it, it verifies the package, click Install. Offline activation documented separately. [P-snippet: support.plugin-alliance.com]
- Standalone per-plugin installers also available; older "legacy" ones may not be in the manager. [P-snippet]
- [V: export flow confirmed from the text of Plugin Alliance support pages (direct fetch 403). Package default name is `Installer.pabundle`. The Installation Manager app must be copied to the drive too. On the offline PC: Import/Install, Import, the manager verifies the package, then Install. Offline activation is separate (the offline PC writes `machine_id.txt`, you take it to an online PC, a `pa.license` file comes back). A third-party vendor (Mastering The Mix) uses the same pattern with one big bundle and notes versions are frozen at bundle time.]
- Complaints: "Download issues with Installation Manager" support article exists; content not read. [U]

### 1.11 Splice desktop app

- Not researched beyond a failed search. [U]
- [V: filled in part, from Splice support pages. The desktop app installs and updates plugins with per-plugin buttons: Install (not installed), Update (newer exists), Reinstall (already current). It has an auto-launch-at-startup preference that can be turned off (macOS login item steps documented; no Windows steps in that article). Installer comes from the Splice download page; there are separate help articles for Windows install failures and for a missing desktop shortcut after update. A third-party catalogue lists an auto-update path on macOS (unconfirmed). Not found: whether it has a background service, how updates are delivered, rollback, offline use.] [P-support pages; mechanism U]

### 1.12 Epic Games Launcher

- Complaints: high memory and VRAM use, some threads tie it to the CEF web browser plugin; one thread about 4 GB VRAM just from opening. Epic staff could not reproduce in one case. [S: forums.unrealengine.com]
- Architecture (CEF shell), delta and manifest details: not fetched. [U]

### 1.13 Microsoft winget, MSIX, App Installer

- winget manifests are YAML split into version, default-locale, installer and extra-locale files; the installer file has `InstallerSha256`. `winget hash` computes it. Private sources can be added. [P-snippet: learn.microsoft.com]
- `winget pin`: not confirmed here. [U] [V: confirmed. Three pin types: pinning (skipped by upgrade --all), blocking, gating (version or range, e.g. 1.2.*). `--force` overrides pin and gating. Docs warn a pinned package can still be upgraded from outside winget.]
- MSIX has a block map (AppxBlockMap.xml) with a hash per 64 KB block, used for incremental download, differential update and integrity check; the block map is signed with the package. [P-snippet: learn.microsoft.com] [V: block map, SHA-256 per 64 KB block, file reuse and differential update confirmed from the page. Differential update works between any two versions, up or down. "Block map is signed with the package" is not on that page; still unverified.]
- `.appinstaller` XML has UpdateSettings (OnLaunch, HoursBetweenUpdateChecks, AutomaticBackgroundTask). [P-snippet]
- Fit for us: MSIX needs a signing certificate trusted by the PC, and installs into a managed package store. Heavy for a private offline tool. [U, reasoning]

### 1.15 Building blocks

| Block | What I confirmed | Licence | Delta | Signing |
|---|---|---|---|---|
| Velopack (vpk + SDK, Rust crate) | Framework for install and auto-update, Rust SDK exists, host on any static file host; `vpk` makes installer, packages, deltas; channels; `--signTemplate` and Azure Trusted Signing hooks for code signing [P docs.velopack.io] [V: also confirmed: official Rust crate `velopack` (UpdateManager, check/download/apply and restart); install layout is one `{root}\current\` folder with packages cached under `%LocalAppData%\{packId}\packages`, NOT versions side by side; downgrade only through an explicit option (AllowVersionDowngrade) and explicit apply; update needs an app restart] | MIT: main repo (GitHub, active, last push 2026-11-09) and Rust crate (crates.io) [V confirmed, P] | Yes, built only when a previous release exists [P] [V: zstd binary patches per file, modes None / BestSpeed (default) / BestSize, client chains deltas or falls back to full by a heuristic, 2 GB per-file limit] | Authenticode via vpk. Own package signature: not found in the docs read [U] |
| Squirrel.Windows | Velopack is the successor path; Velopack has a migration guide [P] [V: Velopack's page does not say Squirrel is unmaintained, but the repo's last release is 2.0.1 (2020-09-27) and last push 2024-07-24, so it is effectively dormant] | MIT [V confirmed via GitHub licence] | Delta nupkg [U] | [U] |
| Tauri updater v2 | Mandatory signature check per artifact; `.sig` files; public key in config; static JSON with `version`, `platforms`, `url`, `signature` [P] [V: docs say the check cannot be disabled; the plugin's Cargo.toml depends on `minisign-verify` 0.3] | `Apache-2.0 OR MIT` (plugins-workspace workspace licence; the updater inherits it) [V confirmed, P] | None; full bundles [P] [V: the docs describe full bundles only and never mention delta] | Own keypair (key generation via CLI) [P] |
| WinSparkle | Ed25519 signature in appcast `sparkle:edSignature`, same scheme as Sparkle [S] [V: README confirms EdDSA (Ed25519) via `winsparkle-tool`, key set as resource or API, signature on the appcast enclosure; legacy DSA deprecated; same appcast format as Sparkle; active, last push 2026-10-31] | MIT [V confirmed from COPYING] | No Windows delta found [S] [V: still unverified; the README text I got lists "delta updates" in its feature list without describing it] | Ed25519 |
| Sparkle (mac) | Deltas listed in appcast with `deltaFrom` and own signature [S] [V: delta support and fallback to full download confirmed by an independent engineering blog (hydraulic.dev); `deltaFrom` field not rechecked] | n/a (mac) | Yes | Ed25519 |
| minisign-verify (Rust) | Tiny, zero-dependency verifier for minisign signatures [S: docs.rs] [V: README confirms zero dependencies, standard and pre-hashed modes, streaming for pre-hashed; the Tauri updater plugin uses it; active, last push 2026-09-25] | MIT [V confirmed from LICENSE; the file also carries an ISC notice for code derived from rust-crypto] | n/a | Ed25519 |
| ed25519-dalek | Ed25519 in Rust [S] | BSD-3-Clause [V confirmed from its Cargo.toml, v3.0.0]; "archived" [V: only the OLD repo dalek-cryptography/ed25519-dalek, whose description says ARCHIVED/MOVED, though GitHub's archive flag is false; the crate now lives in the curve25519-dalek repo, last push 2026-09-24] | n/a | Ed25519 |
| self_update (Rust) | Updates an executable from GitHub/S3 style backends [S] | MIT [S]; an old version flagged for risky deps [S] [V: not rechecked] | no | optional |
| zstd (Rust) | Compression binding [S] | BSD-3-Clause for newer binding [V confirmed: gyscos/zstd-rs, 0.14.4, active, last push 2026-11-12]; C lib dual BSD OR GPLv2 [V confirmed from the facebook/zstd README] | zstd has a dictionary/patch mode [U] [V: Velopack uses zstd to build per-file binary patches, so patching with zstd is real in practice] | n/a |
| qbsdiff (Rust) | bsdiff 4.x compatible patcher [S] | MIT [V confirmed via crates.io, last release 1.4.4 on 2025-08-24] | Yes (binary diff) | n/a |
| minisign (jedisct1 crate) | Signing side [U] | MIT (plus ISC notice for rust-crypto derived code) [V confirmed from LICENSE; active, last push 2026-09-25] | n/a | Ed25519 |
| tray-icon (Rust) | Tray icons on Windows/macOS/Linux [S] | MIT or Apache-2.0 [S] | n/a | n/a |

## 2. Feature table by product

Legend: Y = yes, N = no, ? = not found, "part" = partly. Source tags are in section 1.

| Product | Native UI | Background service | Tray | Account needed | Per-item versions | Rollback | Pin/lock | Delta | Offline bundle | Signed |
|---|---|---|---|---|---|---|---|---|---|---|
| Adobe CC | part (web-view) [S] | Y (many) [S] | ? | Y [U] | Y | Y (Other Versions) | weak (admin file) [S] | ? | enterprise packages [P-snip] | ? |
| NI Native Access 2 | ? | Y (NTKDaemon) [S] | ? | Y | Y | ? | ? | ? | N [P-snip] | ? |
| ArtCraft launcher | Y (egui) [P] | N stated | Y [P] | ? (none stated) | Y (per app) | downgrade exists for all-users installs, undocumented [V] | not stated | ? | loopback mirror only; catalogue cached offline [V] | SHA-256 checked; catalogue Ed25519 [V]; releases carry GPG files, use unconfirmed |
| JetBrains Toolbox | ? | ? | Y [U] | optional [U] | Y | Y (keeps previous) [P] | per-tool channel [S] | ? | N | HTTPS+host check [P] |
| Steam | N (CEF) [U] | Y [U] | Y [U] | Y | branches | via branches/betas [U] | branch/beta [P] | Y (chunks) [P] | offline after download [P] | Y [U] |
| Arturia ASC | ? | ? | ? | Y | Y | ? | ? | ? | licence only [P-snip] | ? |
| iZotope Portal | ? | ? | ? | Y | Y | ? | ? | ? | licence only [P-snip] | ? |
| Waves Central | ? | ? | ? | Y [U] | Y | ? | ? | ? | Y (export) [P-snip] | ? |
| UA Connect | ? | helper (mac) [P-snip] | ? | Y [U] | ? | ? | ? | ? | ? | ? |
| Plugin Alliance IM | ? | ? | ? | Y [U] | Y | ? | ? | ? | Y (export) [P-snip] | verifies pkg [P-snip] |
| Epic launcher | N (CEF) [S] | Y [U] | Y [U] | Y | per game | ? | ? | Y [U] | ? | ? |
| winget | CLI | N | N | N | Y | via version arg [U] | pin [U] | ? | manifest install [S] | SHA-256 [P-snip] |
| MSIX/App Installer | OS | OS | n/a | N | package | ? | UpdateSettings [P-snip] | Y (block map) [P-snip] | sideload [U] | Y [P-snip] |
| Velopack | n/a (library) | N [U] | n/a | N | Y | ? | channels [P] | Y [P] | installer files [U] | Authenticode hook [P] |
| Tauri updater | n/a | N | n/a | N | no | no | no | N [P] | n/a | Y mandatory [P] |

## 3. Copy this

1. Keep the previous version on disk and offer instant rollback. Best: JetBrains Toolbox [P]. Also give a setting and a size readout for clearing it.
2. Show cleanup sizes (leftover folders, download cache) per module. Best: JetBrains Toolbox [P].
3. Export an offline bundle from an online PC, with the manager included in the bundle, then verify before install. Best: Plugin Alliance IM and Waves Central [P-snip].
4. Chunk-level delta with a manifest of chunk hashes, and "build new beside old, then swap". Best: Steam [P]. MSIX block map is the same idea at 64 KB [P-snip].
5. Signed block/hash map covered by the package signature. Best: MSIX [P-snip].
6. Mandatory signature check with a public key built into the client, no switch to turn it off. Best: Tauri updater [P].
7. Static JSON on any static host as the catalogue. Best: Tauri updater, Velopack [P].
8. Never replace a running app. Best: ArtCraft launcher [P].
9. Branch/channel names with a pin (stable, beta). Best: Steam branches [P].
10. Tray as optional and the manager as a normal exe the user starts. ArtCraft launcher has the tray; the "no service" part is ours.
11. Activation done once, then offline use (NI says products run offline after activation [P-snip]). For us there is no activation at all, so skip it.
12. Per-user install location and settable content path. Best: JetBrains (`%LocalAppData%`) [P].

## 4. Avoid this

| Failure mode | Seen in | Why it happens |
|---|---|---|
| Always-on helper services that fail to start or use CPU | Adobe CC, NI (NTKDaemon) [S] | Service does update checks, sync, IPC. Needs admin to start. Breaks when AV blocks it. |
| Web-view shell as the UI | Adobe CEF Helper, Epic launcher [S] | Chromium per window. Memory and VRAM climb. |
| Update prompts that cannot be dismissed | Adobe CC [S] | Manager forces its own update before it lets you run apps. |
| Update-suppression that gets overwritten | Adobe admin prefs [S] | Setting stored where the updater can rewrite it. |
| Rollback missing or hidden | Adobe "Other Versions" absent for some apps [S] | Old versions not kept locally; depends on server availability. |
| Online-only install and activation | NI Native Access [P-snip] | Account and licence check inside the installer path. |
| Content and download folders that collide, long paths, network drives | NI [P-snip/S] | Installer extracts to a temp path under the content path. |
| "Wants to install things on every launch" | NI [S] | Dependency install step re-runs when state check fails. |
| Update loop: says update, update fails, still says update | JetBrains forum [S] | Version compare vs install state disagree. Keep one state file and verify after install. |
| Hash-only trust over HTTPS | ArtCraft launcher (SHA256SUMS.txt) [P] [V: partly corrected; its catalogue is signed and its releases have GPG files, but binary integrity as documented is still the checksum file, and nothing shows the launcher checks the GPG files] | The checksum file sits next to the download, so anyone who can swap one can swap both. Sign the manifest. |
| Hidden, elevated, scripted installs | ArtCraft launcher v0.10.0 [P, V] | A hidden elevated encoded PowerShell route set off behavioural antivirus and files were removed. Use visible prompts or none. |
| Signed catalogue with no freshness check | ArtCraft launcher catalogue [P, V] | No expiry or counter, so an old signed catalogue can be replayed. Use `catalogue_seq` (already in 5.4). |
| Offline mode that only covers licences | Arturia, iZotope [P-snip] | Installers still need a download. |
| Large patches from pack files with shifting offsets | Steam note [P] | Chunks all change. Store modules as many files, or align data. |
| Early-alpha launcher with no documented rollback or pinning | ArtCraft launcher [P] | [V: not only a thin GitHub-release browser (signed catalogue exists), but rollback and pinning are undocumented for users.] |

## 5. Recommended design for our manager

Design rule: the manager is a tool the user runs on purpose, never a resident part of the product. The main app and every module run without it.

### 5.1 Shape

- One small Rust exe (`manager.exe`), Win32 GUI (egui or native-windows-gui style; pick the lightest that renders text well). No web view. [ArtCraft already shows egui works for this class [P]; footprint figures unverified [U]]
- No service, no scheduled task, no autorun. Update check happens only when the user opens the manager, or when the user picks "check now". Optional tray icon: a checkbox, off by default. The tray exists only while the manager is open (no persistent process).
- Single-file CLI mode: `manager.exe apply bundle.cbundle`, `manager.exe lock`, `manager.exe rollback <module>`. Useful for scripts and for the gig laptop.
- Manager refuses to run when the performance flag is set (see 5.8).

### 5.2 Disk layout (per-user, no admin)

```
%LOCALAPPDATA%\<Product>\
  manager\manager.exe               (self-update by swap)
  store\<module-id>\<version>\...   (each version is a complete folder)
  store\<module-id>\current.txt     (name of active version; written atomically)
  state\installed.json              (single source of truth, signed by manager? no: plain, hashed)
  state\lock.json                   (gig lock, see 5.8)
  cache\packages\<hash>.pkg         (downloaded, verified packages; deletable)
  cache\catalogue\catalogue.json + .sig
  logs\
%PROGRAMDATA%\<Product>\            (not used; avoid admin paths)
```

Reasons: JetBrains uses `%LocalAppData%` per user [P]; per-user avoids UAC and avoids a privileged helper (UA Connect and NI show the cost of helpers [P-snip/S]). Keep paths short because NI saw failures from long Windows paths [P-snip].

The main app reads `store\<module>\current.txt` directly. It needs nothing from the manager.

### 5.3 Package format

- One module version = one `.pkg` file: a zip-like container (or a plain folder tree packed with zstd) plus `module.json`.
- `module.json` fields (suggested): `id`, `version` (SemVer), `kind` (effect, instrument, dj, library-tool), `requires_core` (SemVer range), `requires` (other module ids and ranges), `provides` (capabilities or ABI names), `files` (path, size, BLAKE3 or SHA-256, chunk list), `entry` (plugin dll or exe), `arch` (x64), `min_windows`.
- Content addressing: store each file by hash in `cache`, hard-link or copy into the version folder. Lets versions share unchanged files and gives free delta at file level.
- Delta, two options. (a) File-level: new package lists files by hash; client fetches only files it lacks. Simple, robust, same effect as Steam chunking if modules are many files. (b) Chunk-level with fixed ~1 MB chunks like Steam [P] for big sample or model files. Start with (a). Add (b) for files over some size. Avoid bsdiff-style binary diff at first; its licence in Rust (qbsdiff) is unconfirmed [U], and it ties the patch to one exact old file.
- Compression: zstd. Licence of the Rust binding is BSD-3-Clause in current source; C library is dual BSD OR GPLv2 [V confirmed]. Either branch is acceptable for us. Velopack's own deltas are zstd per-file binary patches (chunk and file level delta both exist in the wild) [V].

### 5.4 Catalogue format

- `catalogue.json` plus `catalogue.json.sig` on a static host (or a folder for offline). Modelled on Tauri's static JSON and winget's split manifests [P].
- Contents: `schema`, `generated_at`, `catalogue_seq` (monotonic number), `core` (versions and channel pointers), `modules` (id, name, kind, versions[] with `url`, `size`, `sha256`, `signature`, `requires`), `setups` (named sets of module ids with version ranges), `channels` (stable, beta).
- Sign the whole file. The manager rejects a catalogue whose `catalogue_seq` is lower than the last one it accepted (stops replay/rollback attack), and whose `generated_at` is far in the future.
- Setups are just named lists in the catalogue. Picking a setup writes a "wanted" list; installing makes the store match it.

### 5.5 Update flow

1. User opens manager. It reads `installed.json` and the cached catalogue (works offline).
2. "Check" (explicit): fetch `catalogue.json` and `.sig`, verify, check sequence number.
3. Show a diff: module, installed version, available version, size to download, release notes. Per-module Update, or Update all. Policy per module: `manual` (default), `notify`, `pinned`. No auto-install while the app is running.
4. Download with HTTP range resume to `cache`, verify hash and signature, extract into `store\<module>\<new-version>` (new beside old, like Steam [P]).
5. Run a quick self-check (file hashes and that the entry file loads as a PE with right arch). Only then write `current.txt` atomically (write temp, rename).
6. Keep the previous version folder. Record in `installed.json` `previous`.
7. If any step fails, nothing changes: `current.txt` still points at the old version.

### 5.6 Rollback

- One step back per module: set `current.txt` to `previous`, swap `previous` and `current` in `installed.json`. Takes under a second, needs no network. Best-of-breed reference: JetBrains instant rollback [P].
- Keep exactly one previous version by default. Setting "keep N" for people with space. Show disk use per module (JetBrains-style cleanup view [P]).
- Rollback is refused when the older module fails `requires_core` against the installed core; the UI says why. If core was updated, "roll back core" is offered first.

### 5.7 Offline bundles

- `manager.exe export --setup <name> --target win-x64 --out D:\bundle` on an online PC writes: catalogue snapshot + signature, the needed `.pkg` files, a copy of `manager.exe`, and `bundle.json` with all hashes. Mirrors Plugin Alliance and Waves exports [P-snip].
- On the offline PC: run `manager.exe` from the bundle, it verifies every file and signature, then installs. Resume if interrupted.
- Bundle can also be an incremental "update pack" that holds only changed files against a stated base catalogue sequence.
- No sample content problem like Waves [P-snip]: put big libraries in their own modules so bundles stay explicit.

### 5.8 Gig lock and performance mode

What a lock must do: freeze the installed set so no update, install or removal can change it, and keep the manager from running.

- `state\lock.json`: `{locked: true, since, set_hash, note}` where `set_hash` is a hash over `installed.json` and all `current.txt` values.
- Manager behaviour when locked: starts, shows "Locked", and offers only Unlock and read-only views. No network call is made while locked (no check, no tray, no download).
- Main app behaviour (this is what enforces "never running during a performance"): at startup and on a timer, the app compares the live `set_hash` against `lock.json`. If locked and equal, it shows a lock icon. If locked and different (someone edited the folder), it warns loudly but still starts from `current` as it is. The app also holds a named mutex `Global\<Product>.Performance` while it is open.
- Manager checks that mutex at launch and refuses to start when it exists ("main app is running"). Also refuses when the DJ module reports live mode through the same mutex or a `state\performance.flag` file. This is a convention, not a security boundary. A user can still delete the file. [design inference U]
- Windows Job-object or ACL hardening (making `store\` read-only while locked) is possible: set NTFS read-only attributes on `store\` and `state\` during lock. It stops accidents, not a determined admin. [design inference U]
- Lock includes the core. "Gig-ready" check (before locking): all module hashes verify, `requires` satisfied, one previous version retained for each module, last successful launch recorded for each. This last item is a suggestion, not found in any product. [U]
- Do not use a service to watch. No process stays alive.

### 5.9 Signing and verification

Two layers, because they solve different problems.

1. Authenticode on `manager.exe` (and on plugin DLLs if they are loaded by other hosts). Purpose: SmartScreen and AV reputation. Cost: a certificate, and for a private never-distributed app it may not be worth it. Velopack's `vpk` has hooks to run a signing command or Azure Trusted Signing [P], if you choose it. Whether Authenticode matters on a single personal laptop: low. Unsigned exe on your own PC works; SmartScreen warns only for files with Mark-of-the-Web (downloaded via browser). Files copied from USB or fetched by the manager itself do not carry that mark by default. [U, technical inference, test it] [V: partly confirmed. Microsoft says Mark of the Web is added by default only to files from the Internet or Restricted-sites zones, and only on NTFS (not FAT32 drives). An independent Microsoft engineer's write-up says only browsers and Explorer copies from network shares usually get it, and that unsigned new files have no reputation. Not confirmed: that a manager's own HTTP download stays unmarked (depends on whether the client writes the stream; test it). New risk: Defender attack-surface-reduction rules "Block untrusted and unsigned processes that run from USB" and "Block executable files from running unless they meet a prevalence, age, or trusted list criterion" exist; their default state on a given laptop was not verified. If the gig laptop has them on, an unsigned exe run from a USB bundle would be blocked. "Low" is too confident. Test on the target laptop.]
2. Your own Ed25519 signatures on the catalogue and on each package (minisign format). Purpose: trust that the catalogue and packages came from you, with no certificate authority and no internet. Public key embedded in `manager.exe`; second backup public key embedded for key rotation. Same approach as Tauri (key in config, mandatory check [P]) and Sparkle/WinSparkle (Ed25519 [S]).
- Rust: `minisign-verify` (MIT, tiny, zero dependencies [S]) in the manager; the full `minisign` crate or `minisign` CLI on the build side.
- Verify order: catalogue signature, then sequence number, then package hash, then package signature, then per-file hashes during extraction.
- Key care: Tauri docs warn that losing the private key means you cannot update existing users [P]. Keep two keys; store the secret key offline.

### 5.10 Self-update of the manager

- Treated as a normal module called `manager`. Download to `cache`, verify, then the new exe swaps the old one when the old one exits (small helper step `manager.exe --finish-update`, no resident helper). A running app is never replaced [P-ArtCraft]. Manager does not update during lock.

### 5.11 Open-source building blocks from Rust (GPL fine)

| Need | Candidate | Licence | Status |
|---|---|---|---|
| Signature verify | minisign-verify | MIT [V confirmed] | active; also what the Tauri updater uses [V] |
| Signature make | minisign (jedisct1) | MIT (+ISC notice) [V confirmed] | active [V] |
| Ed25519 | ed25519-dalek | BSD-3-Clause [V confirmed] | old repo archived/moved; crate maintained in curve25519-dalek repo [V] |
| Compression | zstd | BSD-3-Clause binding, C lib BSD OR GPLv2 [V confirmed] | |
| Hashing | sha2 / blake3 crates | [U] | not researched here |
| HTTP with resume | reqwest or ureq | [U] | not researched here |
| Tray | tray-icon | MIT or Apache-2.0 [S] | |
| Self swap | self_update (MIT) or own 50 lines [S] | | watch pinned deps [S] |
| Full updater framework | Velopack (Rust SDK) | MIT, repo and crate [V confirmed] | [V: do not adopt for this design. It installs to one `current` folder, so it cannot keep versions side by side or give instant offline rollback without extra work, and its signing is Authenticode only (no own Ed25519 found). Study its delta design (zstd per-file patches, chained deltas, full-download fallback heuristic) instead.] |
| Delta (binary) | qbsdiff | MIT [V confirmed] | prefer file/chunk delta first |
| GUI | egui (ArtCraft uses it [P]) | MIT or Apache-2.0 [U] | |

Do not adopt Tauri's updater: it brings a web view stack, and it has no delta [P]. Do not adopt WinSparkle: C library, Windows UI, no delta found [S]. Their manifest and signing ideas are worth copying.

## 6. What I could not verify

[V: this list is the original researcher's. Section 9.3 is the current list after the validation pass; several items below were settled there.]

- NI: Native Access 2 UI technology, its install layout, and "what NI changed" (Dev Talks page body did not load). Offline guidance only from search snippets.
- Adobe: current official text for auto-update controls, offline and air-gapped flow, plugin/extension manager, sign-in rules, process list and memory figures (only forum and third-party blogs).
- ArtCraft launcher: any manifest schema, offline mode, rollback, pinning, signing beyond macOS, release dates. Version number is inconsistent between sources (0.2.1 in one search result, 0.19.2 on the site).
- JetBrains: current auto-update default, whether downloads carry signatures, Toolbox memory use.
- Steam: offline mode, client footprint, user-side version pinning.
- Arturia ASC, iZotope Product Portal, UA Connect, Splice, Epic: architecture, update controls, offline install, memory use. Splice not found at all.
- Waves Central and Plugin Alliance: only support-page snippets; no complaints research.
- Velopack: install layout, rollback, offline, licence of main repo, how deltas interact with signing. Squirrel: licence. WinSparkle: licence, delta. Tauri updater plugin: licence. qbsdiff: licence. `minisign` crate: licence file.
- winget: `winget pin`, official offline flow. MSIX: practical fit for a private app without a trusted certificate.
- All footprint numbers (disk, RAM) except one user-reported Adobe figure.
- Design claims in section 5 about SmartScreen/Mark-of-the-Web, NTFS read-only locking, and the mutex lock are my own reasoning, not tested.

## 7. Open questions

1. Is a code-signing certificate worth it for a private app on a few known laptops? Test the manager on a clean Windows 11 with and without Authenticode.
2. Delta: are modules mostly many small files (file-level delta enough) or a few big binaries (chunking needed)?
3. How do modules declare shared dependencies (audio engine ABI, VC runtime, sample libraries)? Proposal: `provides`/`requires` on named ABI versions, not module versions.
4. Must the DJ module's live state be visible to the manager (mutex or file), or is the main app's mutex enough?
5. What does "one step back" mean for the core and for a module that needs a newer core?
6. Should the lock block rollback too, or allow it as an emergency exit?
7. Where do user data (settings, libraries, presets) live so rollback never touches them? Suggest `%APPDATA%\<Product>\user`, outside `store`.
8. Does the manager need a way to move the store to another drive (Toolbox has a setting [P]; NI warns about long and network paths [P-snip])?
9. Setups: can a setup pin exact module versions (reproducible gig set), and can a setup be exported as a bundle with one click?
10. Key management: where is the secret signing key kept, and what is the recovery plan if it is lost?

## 8. Sources (accessed 2026-11-13)

Primary or vendor:

- https://github.com/storytold/craft-launcher (README via raw.githubusercontent.com/storytold/craft-launcher/main/README.md)
- https://getartcraft.com
- https://www.jetbrains.com/help/toolbox-app/frequently-asked-questions.html
- https://blog.jetbrains.com/toolbox-app/2023/11/toolbox-app-2-1-is-now-available/ (search snippet only)
- https://partner.steamgames.com/doc/sdk/uploading
- https://v2.tauri.app/plugin/updater/
- https://docs.velopack.io/ and https://docs.velopack.io/packaging/overview and https://docs.velopack.io/migrating/squirrel (snippet)
- https://helpx.adobe.com/download-install/using/acc/install-previous-version.html (snippet)
- https://helpx.adobe.com/creative-cloud/packager/creating-packages.html and https://helpx.adobe.com/enterprise/using/package-apps-admin-console.html (snippets)
- https://helpx.adobe.com/ie/creative-cloud/apps/troubleshoot/background-processes-issues/content-synchronizer-high-cpu-usage-on-windows.html (snippet)
- https://support.native-instruments.com/support/solutions/articles/69000879242-native-access-changing-install-locations (snippet)
- https://support.native-instruments.com/support/solutions/articles/69000879271-offline-activation-of-native-instruments-products (snippet)
- https://community.native-instruments.com/discussion/4335/native-access-2-faq (title only loaded; claims taken from search summary)
- https://www.waves.com/support/install-activate-products-on-offline-computers (snippet)
- https://support.plugin-alliance.com/hc/en-us/articles/52323608982292 and https://support.plugin-alliance.com/hc/en-us/articles/9760061776669 (snippets)
- https://support.arturia.com/hc/fr/articles/26509123839516 (snippet)
- https://support.izotope.com/hc/en-us/articles/6658199993361 (snippet)
- https://help.uaudio.com/hc/articles/13950463622676 (snippet)
- https://learn.microsoft.com/windows/package-manager/package/manifest (snippet)
- https://learn.microsoft.com/en-us/windows/msix/desktop/managing-your-msix-deployment-update and https://learn.microsoft.com/en-us/windows/msix/app-installer/update-settings (snippets)
- https://www.sparkle-project.org/documentation/delta-updates/ (snippet)

Secondary or community (unverified):

- https://community.native-instruments.com/discussion/48255/native-access-2-installation-failed-ntkdaemon-service-won-t-start-windows-11-pro
- https://community.native-instruments.com/discussion/19336/native-access-wants-to-install-stuff-whenever-i-launch-it-how-to-make-this-stop
- https://community.adobe.com/questions-624/how-to-disable-updates-of-creative-cloud-desktop-app-672598
- https://community.adobe.com/questions-729/13-background-processes-360mb-general-bloat-why-1421573
- https://blog.gridinsoft.com/adobe-desktop-service-exe/
- https://forums.unrealengine.com/t/massive-bug-in-epic-games-launcher-vram-usage/2231906
- https://toolbox-support.jetbrains.com/hc/en-us/community/posts/360002684039-Jetbrains-Toolbox-wants-to-update-but-it-is-latest-Every-update-fails
- https://axeetech.com/artcraft-free-adobe-microsoft-office-alternatives/ (ArtCraft review)
- https://lib.rs/crates/velopack, https://docs.rs/crate/minisign-verify/latest, https://lib.rs/crates/minisign-verify, https://deps.rs/crate/self_update/0.41.0, https://docs.rs/crate/zstd/0.14.1, https://docs.rs/crate/qbsdiff/1.4.4/source/README.md, https://docs.rs/crate/tray-icon/0.22.2/source/README.md
- https://hydraulic.software/blog/20-deltas-diffed.html (appeared in results; not read)

## 9. Validation pass (2026-11-13)

Checker: independent reviewer. Method: primary sources first (vendor docs, support pages, official repositories and their licence files, GitHub API for repo state, engineering blogs). Nothing in the original was assumed right. Where a vendor site refused direct fetch (HTTP 403: Adobe help, NI support articles, Plugin Alliance support, JetBrains blog) I used the official page text shown in search results and say so in the note. No source code was copied. No reverse engineering was done or suggested.

Verdicts: confirmed = a source I saw agrees. corrected = partly right, body text fixed. wrong = a source shows the opposite. still unverified = a real attempt failed, the note says what would settle it.

**Count: 76 claims checked. 42 confirmed, 13 corrected, 1 wrong, 20 still unverified.**

### 9.1 Table

| # | Claim (original wording) | Verdict | Source URL | Note |
|---|---|---|---|---|
| 1 | Toolbox "keeps the previous version of each tool for instant rollback by default; a toggle removes them" | confirmed | https://www.jetbrains.com/help/toolbox-app/frequently-asked-questions.html | FAQ names the toggle "Keep previous versions of tools to enable instant rollback" in Settings > Tools. |
| 2 | Toolbox "cleanup screens show leftover directories and download cache sizes" | confirmed | same | Per tool or all at once. |
| 3 | Toolbox downloads "verified to come from downloads.jetbrains.com over HTTPS; signature check not stated" | confirmed | same | FAQ confirms host and HTTPS; no signature check mentioned. |
| 4 | Toolbox "install location is settable" | confirmed | same | Tools section of Settings. |
| 5 | Toolbox settings file `%LOCALAPPDATA%\JetBrains\Toolbox\.settings.json` with network timeout keys | still unverified | https://www.jetbrains.com/help/toolbox-app/toolbox-app-settings.html (404) | Page not found. Looking at the file on a machine with Toolbox would settle it. |
| 6 | Toolbox auto-update default | still unverified | https://www.jetbrains.com/help/idea/update.html | Docs show where the toggle is, not its default. A 2017 blog says default off. Install Toolbox and read the toggle to settle it. |
| 7 | Toolbox 2.1: previous versions cleaned up after three days | still unverified | https://blog.jetbrains.com/toolbox-app/2023/11/toolbox-app-2-1-is-now-available/ (403) | Blog refused fetch. Reading the page in a browser settles it. |
| 8 | Toolbox offline: "FAQ does not cover it" | confirmed | same FAQ | Absent from the page. |
| 9 | Steam: files split into ~1 MB chunks, only changed chunks sent | confirmed | https://partner.steamgames.com/doc/sdk/uploading | Page also says chunks are compressed and encrypted, and calls the patching "binary deltas". |
| 10 | Steam client "builds new files beside old, then deletes old and moves new in" | confirmed | same | Page adds that this is slow for large pack files. |
| 11 | Steam: content stays available offline after update download begins | confirmed | same | Same page. |
| 12 | Steam: user-side version pin, offline mode | still unverified | https://help.steampowered.com/en/wizard/HelpWithSteamIssue/?issueid=805 | Offline Mode exists (support article). User-side version pin not found. Valve client docs on branch selection, or a test in the client, would settle it. |
| 13 | Waves Central offline installer flow (Create, target OS, `install.cen`, no sample libraries) | confirmed | https://www.waves.com/support/install-activate-products-on-offline-computers | Also: licences not included, activate to USB first; V14+ run in demo mode without licence. |
| 14 | Waves: ~10 plugins took 8 to 9 minutes (forum) | still unverified | none | Forum figure only. Time one export. |
| 15 | Plugin Alliance Installation Manager exports an offline package and verifies on import | confirmed | https://support.plugin-alliance.com/hc/en-us/articles/52323666725652-Can-I-use-the-Installation-Manager-on-an-offline-machine | Direct fetch 403; official support page text seen in search results. Package `Installer.pabundle`; manager must be copied too; offline activation is separate (`machine_id.txt`, `pa.license`). |
| 16 | Native Access 2 "needs internet to install, activate and update" | confirmed | https://support.native-instruments.com/support/solutions/articles/69000879293-native-access-2-faq | Direct quote in NI FAQ; products run offline once activated. |
| 17 | NI offline activation discontinued in 2017 | confirmed | https://support.native-instruments.com/support/solutions/articles/69000879271-offline-activation-of-native-instruments-products | Discontinued September 2017. |
| 18 | NTKDaemon is a background service Native Access depends on [S] | corrected | https://support.native-instruments.com/support/solutions/articles/69000879267-native-access-freezes-on-installing-dependencies-at-startup | Upgraded from [S] to vendor-confirmed: NI articles name the Windows service NTKDaemonService, tell users to start it in services.msc or run a standalone NTKDaemon installer, and mention macOS Full Disk Access. What it does is not stated by NI. Failure frequency stays forum-only. |
| 19 | Native Access 2 UI technology | still unverified | https://community.native-instruments.com/discussion/comment/45350 | "Dev Talks: Why We Transformed Native Access" body did not load a second time. Reading it in a browser settles it. |
| 20 | NI complaints (service will not start, dependency install slow, installs on every launch) | confirmed | https://community.native-instruments.com/discussion/48255/native-access-2-installation-failed-ntkdaemon-service-won-t-start-windows-11-pro | User reports, plus NI articles that treat the service failing to start as a known case. Rate not measured. |
| 21 | Adobe: previous versions kept by turning on auto-update and unticking "Remove previous versions" | confirmed | https://helpx.adobe.com/download-install/apps/download-install-apps/creative-cloud-apps/install-previous-versions-creative-cloud-apps.html | Direct fetch 403; official text in search results. Wording varies: "Remove older versions". Advanced options only show when Auto-update is on. |
| 22 | Adobe update controls: admin-prefs file overwritten, blocking Update dialog [S] | corrected | https://helpx.adobe.com/enterprise/using/manage-self-service-policies.html | Official controls added to body: self-service policies (toggle visible only if admin enables "Automatically update all applications", "Enforce auto-update", "Restricted" disables the Apps panel) and package option "Disable auto-update for end-users". The "overwritten on first launch" report stays forum-only. |
| 23 | Adobe: many background processes (CEF Helper, CoreSync...) [S] | corrected | https://helpx.adobe.com/download-install/apps/troubleshoot/app-settings-issues/login-item-issues-macos-ventura.html | Adobe itself says its login items are required and turning them off breaks apps and sync; the supported way to stop is to quit per session. The exact process list and the "13 processes, 360 MB" figure stay forum-only. |
| 24 | Adobe true air-gapped / offline flow | still unverified | https://helpx.adobe.com/enterprise/using/package-apps-admin-console.html | Admin Console packages exist, no air-gapped statement seen. Adobe enterprise deployment guides read in a browser, or a test on an offline PC, would settle it. |
| 25 | Adobe: Adobe ID sign-in required | still unverified | none | Not stated in any page I could read. Adobe's system requirements page would settle it. |
| 26 | Adobe: Creative Cloud Packager no longer developed | still unverified | https://helpx.adobe.com/creative-cloud/packager/creating-packages.html | Not rechecked. |
| 27 | ArtCraft launcher: native Rust, egui, no Electron, no web view; web build in WebAssembly | confirmed | https://raw.githubusercontent.com/storytold/craft-launcher/main/README.md | README text. Repo has crates `core`, `native`, `ui-egui`. |
| 28 | ArtCraft version "inconsistent; do not cite a version" | corrected | https://api.github.com/repos/storytold/craft-launcher/releases?per_page=3 | Latest release v0.19.2 (2026-11-12), v0.19.1 an hour earlier. Site links v0.19.2. README uses a placeholder. "v0.2.1" was stale. |
| 29 | ArtCraft: "No manifest schema is described" | wrong | https://raw.githubusercontent.com/storytold/craft-launcher/main/docs/hosted-catalog.md | The repo documents a bundled `catalog.toml` and a hosted `launcher-catalog.toml` with Ed25519 `.sig`, one pinned public key, size limits, signed cache and fallback chain. It states there is no freshness counter. |
| 30 | ArtCraft: "SHA-256 only"; "not stated whether the checksum file is signed" | corrected | https://api.github.com/repos/storytold/craft-launcher/releases?per_page=3 | Releases include detached GPG `.asc` for each installer and for `SHA256SUMS.txt`, plus `release-signing-key.asc`. Catalogue is Ed25519-signed. Whether the launcher itself verifies the GPG files: not found. Reading the launcher's public update code, or a test with a tampered file, would settle it. |
| 31 | ArtCraft: Windows/Linux signing not stated | still unverified | https://raw.githubusercontent.com/storytold/craft-launcher/main/docs/incident-2026-10-windows-antivirus.md | Incident doc calls the launcher "signed" in passing; no certificate detail. Check the installed MSI's digital signature on Windows. |
| 32 | ArtCraft: `ARTCRAFT_LAUNCHER_DOWNLOAD_BASE` makes it ask only the mirror | corrected | README (same URL as 27) | True only when the value is a loopback address. |
| 33 | ArtCraft: no offline mode, rollback, pinning, auto-start, channels (absent from README) | corrected | https://raw.githubusercontent.com/storytold/craft-launcher/main/docs/incident-2026-10-windows-antivirus.md | README is silent, but the incident doc mentions "all-users downgrades", so a downgrade path exists in code. Catalogue has an offline fallback. Pinning, channels, auto-start still not found. |
| 34 | ArtCraft licence MIT or Apache-2.0; name and logo are trademarks | confirmed | https://github.com/storytold/craft-launcher (files `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`) | GitHub's widget shows Apache-2.0 only; both files exist and the README says either at your option. Bundled assets have their own licences (`ATTRIBUTION.md`). |
| 35 | ArtCraft: "early alpha", 550 issues + 230 PRs | confirmed | https://api.github.com/repos/storytold/craft-launcher | GitHub counts 780 issues and PRs together. Last push 2026-11-12. |
| 36 | ArtCraft: "no subscription required"; account use not stated | confirmed | https://getartcraft.com | Site names no specific licence; points to GitHub. |
| 37 | Arturia ASC: offline activation by file, licence only | confirmed | https://support.arturia.com/hc/en-us/articles/26509123839516-How-to-activate-your-software-without-internet-Offline-activation | Request file `.ascr`, authorised file `.ascl`, stay logged in in offline mode. |
| 38 | iZotope: offline authorisation via challenge-response file "from your account" | corrected | https://support.izotope.com/hc/en-us/articles/47669539023629-How-to-authorize-your-iZotope-software | The code goes to iZotope Customer Support, who return the file. Product Portal no longer handles subscription products (Native Access does). |
| 39 | UA Connect: privileged helper on macOS (inference) | still unverified | https://help.uaudio.com/hc/articles/13950463622676 | Only inference from a cleaner-tool article. A UA statement on the helper, or a look at the installed app on a Mac, would settle it. |
| 40 | UA Connect: "Offline install: nothing found" | corrected | https://help.uaudio.com/hc/en-us/articles/360051064611-UAD-Offline-Authorization | UA says internet is needed first to get UA Connect, sign in and install; installers are also on the UAD Software Archives; offline authorisation exists by file (UAD-2) or local licence/iLok (native). |
| 41 | Splice: "not researched" (could not find) | still unverified | https://support.splice.com/en/collections/7183371-desktop-app-installation | Gap partly filled (Install/Update/Reinstall buttons, auto-launch setting, install-fix articles; see 1.11). Update mechanism, background service, rollback, offline: not found. Splice's own docs or an install test would settle it. |
| 42 | Epic launcher: CEF shell, delta and manifest details not fetched | still unverified | https://forums.unrealengine.com/t/massive-bug-in-epic-games-launcher-vram-usage/2231906 | Not researched further; Epic is a minor input to the design. |
| 43 | `winget pin` | confirmed | https://learn.microsoft.com/en-us/windows/package-manager/winget/pinning | Three types: pinning, blocking, gating; `--force` overrides; pinned packages can still change outside winget. |
| 44 | winget manifest split into files, `InstallerSha256`, `winget hash`, private sources | still unverified | https://learn.microsoft.com/windows/package-manager/package/manifest | Not rechecked (snippet only in original). |
| 45 | MSIX block map: SHA-256 per 64 KB block, differential update | confirmed | https://learn.microsoft.com/en-us/windows/msix/desktop/managing-your-msix-deployment-update | Works between any two versions, up or down. |
| 46 | MSIX: block map "signed with the package" | still unverified | same | Not stated on that page. The MSIX packaging and signing docs would settle it. |
| 47 | `.appinstaller` UpdateSettings (OnLaunch, HoursBetweenUpdateChecks, AutomaticBackgroundTask) | still unverified | https://learn.microsoft.com/en-us/windows/msix/app-installer/update-settings | Not rechecked. |
| 48 | Velopack builds deltas, only when a previous release exists | confirmed | https://docs.velopack.io/packaging/overview and https://docs.velopack.io/packaging/deltas | zstd per-file patches; modes None, BestSpeed (default), BestSize; chained deltas; heuristic fallback to full; 2 GB per-file limit. |
| 49 | Velopack has a Rust crate | confirmed | https://docs.velopack.io/getting-started/rust | Official crate `velopack`; UpdateManager with check, download, apply-and-restart. |
| 50 | Velopack licence: main repo not confirmed; crate MIT [S] | confirmed | https://api.github.com/repos/velopack/velopack | Repo MIT, active (push 2026-11-09). Crate MIT per https://crates.io/api/v1/crates/velopack. |
| 51 | Velopack `--signTemplate` and Azure Trusted Signing hooks | confirmed | https://docs.velopack.io/reference/cli/content/vpk-windows | Also `--signParams` (signtool). |
| 52 | Velopack channels | confirmed | https://docs.velopack.io/packaging/overview | `releases.{channel}.json`. |
| 53 | Velopack own (non-Authenticode) package signature: not found | still unverified | https://docs.velopack.io/reference/cli/content/vpk-windows | None found in the docs I read. The Velopack signing guide, which I did not open, would settle it. |
| 54 | Velopack install layout "unconfirmed"; design assumes side-by-side versions | confirmed | https://docs.velopack.io/migrating/squirrel | Single `{root}\current\` folder; packages cached in `%LocalAppData%\{packId}\packages`; downgrade only via an explicit option. Not side by side. Changes a recommendation (see 9.2). |
| 55 | Squirrel.Windows licence "I think MIT" | confirmed | https://api.github.com/repos/Squirrel/Squirrel.Windows | MIT. |
| 56 | Squirrel: "Velopack is the successor path" (implies a live project) | corrected | https://api.github.com/repos/Squirrel/Squirrel.Windows/releases?per_page=1 | Last release 2.0.1 on 2020-09-27; last push 2024-07-24. Dormant. Velopack's page does not use the word unmaintained. |
| 57 | Tauri updater: mandatory signature, public key in config | confirmed | https://v2.tauri.app/plugin/updater/ | Docs say it cannot be disabled. |
| 58 | Tauri updater: static JSON with `version`, `platforms`, `url`, `signature` | confirmed | same | Also optional `notes`, `pub_date`; whole file validated first. |
| 59 | Tauri updater: no delta, full bundles | confirmed | same | Docs never mention delta. |
| 60 | Tauri updater plugin licence not confirmed | confirmed | https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/Cargo.toml | Workspace licence `Apache-2.0 OR MIT`; updater inherits it. |
| 61 | Tauri docs: losing the private key means no updates for existing users | confirmed | https://v2.tauri.app/plugin/updater/ | Stated plainly. |
| 62 | WinSparkle: Ed25519 in appcast | confirmed | https://raw.githubusercontent.com/vslavik/winsparkle/master/README.md | `winsparkle-tool`; legacy DSA deprecated; active (push 2026-10-31). |
| 63 | WinSparkle licence not confirmed | confirmed | https://raw.githubusercontent.com/vslavik/winsparkle/master/COPYING | MIT. |
| 64 | WinSparkle: no Windows delta found | still unverified | https://raw.githubusercontent.com/vslavik/winsparkle/master/README.md | The README text lists "delta updates" in its feature list but did not describe it. The WinSparkle docs site, or a test appcast with a delta enclosure, would settle it. |
| 65 | Sparkle (mac) has deltas | confirmed | https://www.hydraulic.dev/blog/20-deltas-diffed.html | Binary patch with fallback to full download. `deltaFrom` field not rechecked. |
| 66 | minisign-verify: tiny, zero-dependency, MIT | confirmed | https://raw.githubusercontent.com/jedisct1/rust-minisign-verify/master/README.md and /LICENSE | Standard and pre-hashed, streaming for pre-hashed. Used by the Tauri updater (v2.14.1 depends on 0.3). |
| 67 | `minisign` crate licence not read | confirmed | https://raw.githubusercontent.com/jedisct1/rust-minisign/master/LICENSE | MIT (+ISC notice for rust-crypto derived code). |
| 68 | ed25519-dalek BSD-3-Clause | confirmed | https://raw.githubusercontent.com/dalek-cryptography/curve25519-dalek/main/ed25519-dalek/Cargo.toml | v3.0.0. |
| 69 | ed25519-dalek GitHub repo "archived" | corrected | https://api.github.com/repos/dalek-cryptography/ed25519-dalek | Only the old repo (description "ARCHIVED/MOVED"; archive flag false). The crate is maintained in the curve25519-dalek monorepo (push 2026-09-24). |
| 70 | zstd Rust binding licence (BSD-3 recent, MIT old) | confirmed | https://raw.githubusercontent.com/gyscos/zstd-rs/main/Cargo.toml | BSD-3-Clause, v0.14.4, active (push 2026-11-12). |
| 71 | zstd C library dual BSD / GPLv2 | confirmed | https://raw.githubusercontent.com/facebook/zstd/dev/README.md | "BSD OR GPLv2". |
| 72 | qbsdiff licence not confirmed | confirmed | https://crates.io/api/v1/crates/qbsdiff | MIT; last release 1.4.4, 2025-08-24. |
| 73 | `self_update` MIT, `tray-icon` MIT/Apache, `egui` MIT/Apache | still unverified | none rechecked | Reading each LICENSE file would settle it; not done, low impact. |
| 74 | Mark-of-the-Web only on browser downloads; USB copies and manager-fetched files unmarked (inference) | corrected | https://learn.microsoft.com/en-us/microsoft-365-apps/security/internet-macros-blocked and https://textslashplain.com/2024/11/15/best-practices-for-smartscreen-apprep/ | Microsoft: MOTW is added by default only for Internet/Restricted zones, and only on NTFS. An independent Microsoft engineer's write-up: mostly browsers and Explorer copies from network shares. A manager's own download: untested. |
| 75 | Authenticode "low" value on a personal laptop | corrected | https://learn.microsoft.com/en-us/defender-endpoint/defender-endpoint-demonstration-attack-surface-reduction-rules | Defender ASR rules exist that block unsigned processes run from USB and executables lacking reputation. Default state on the target laptop not verified. The ArtCraft incident also shows behavioural AV can remove files. Raise the priority of testing; do not call it low. |
| 76 | Design claims: NTFS read-only lock, mutex-based gig lock (author's inference) | still unverified | none | These are design inferences, not facts to look up. A test on the Yoga laptop settles them. |

### 9.2 Corrections that change the recommendation

1. **Velopack is out for this design.** It installs into a single `current` folder and downgrades only through an explicit option. It cannot give side-by-side versions or instant offline rollback without extra code, and its signing is Authenticode only. The original said "consider only if we accept its install layout". Now settled: do not adopt. Copy its delta idea (zstd per-file patches, chained deltas, full-download fallback by size heuristic). Delta and a Rust crate do exist, as the original hoped.
2. **ArtCraft's launcher already does signed catalogues.** Ed25519, one pinned key, signed cache, bundled fallback. This confirms our section 5.4 and 5.9 approach, and our `catalogue_seq` fixes the gap its own doc admits (no freshness check). The original statements "SHA-256 only" and "no manifest" are wrong; the lesson line "thin GitHub-release browser" is softened. Its GPG-signed release files are unused as far as I can tell.
3. **Authenticode priority goes up, not down.** The original called it low value for a private laptop. Defender ASR rules can block unsigned executables run from USB or lacking reputation, and ArtCraft's launcher lost files to a behavioural AV detection (hidden elevated PowerShell). Add a test to the plan: run the unsigned manager from a USB bundle on the gig laptop under its real Defender policy. Section 7 question 1 stays open but is now a must-test.
4. **Avoid hidden, elevated, scripted installs.** New "avoid" row. Our per-user, no-admin layout already avoids this.
5. **Offline bundle design is confirmed, with two details to add.** Plugin Alliance requires the manager to travel inside the bundle (already in 5.7) and keeps activation separate; Waves excludes licences and sample libraries. Our bundle should state plainly what it does not contain.
6. **JetBrains rollback is confirmed**, so "copy this" item 1 stands. Its auto-update default and the three-day cleanup stay unverified, so do not copy a default from JetBrains.
7. **Rust building blocks:** `minisign-verify` is further supported because Tauri's own updater uses it. `ed25519-dalek` is fine; the "archived" worry applied only to its old repo.

No other recommendation changed. Steam's build-beside-then-swap, the MSIX 64 KB block map, Tauri's mandatory check, and Waves and Plugin Alliance offline export all held up.

### 9.3 Still unverified after a real attempt, and what would settle each

- Toolbox: `.settings.json` path and keys; auto-update default; three-day cleanup. Settle: install Toolbox, or read the blog page in a browser.
- Steam: user-side version pin. Settle: Valve client docs, or a test in the client.
- Waves: 8 to 9 minute export time. Settle: time one export.
- Native Access 2: UI technology. Settle: the "Dev Talks" post in a browser.
- Adobe: air-gapped flow, sign-in rule, Packager status. Settle: Adobe enterprise deployment guides in a browser; a test PC.
- ArtCraft: whether the launcher verifies the GPG files; Windows signing of the launcher; pinning, channels, auto-start. Settle: read the launcher's public source, or check the installed MSI's digital signature.
- UA Connect macOS helper. Settle: a UA statement, or a look at the installed app on a Mac.
- Splice: update mechanism, service, rollback, offline. Settle: Splice docs or an install test.
- Epic launcher internals. Low impact.
- winget manifest details; MSIX block map signing; `.appinstaller` UpdateSettings. Settle: read the Microsoft pages (snippet-only in the original).
- Velopack: own package signature. Settle: read the Velopack signing guide.
- WinSparkle delta. Settle: WinSparkle docs site or a test appcast.
- Licences of `self_update`, `tray-icon`, `egui`. Settle: read each LICENSE file.
- Design inferences: NTFS read-only lock, mutex gig lock, a manager-downloaded file carrying no Mark-of-the-Web, Defender ASR defaults on the gig laptop. Settle: tests on the Yoga laptop and the gig laptop.
