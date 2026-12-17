# GitHub Release Tags Audit (`nozinoz/combine-suite-releases`)

- **Audit Date:** 2026-12-17
- **Repository:** `nozinoz/combine-suite-releases`
- **Mode:** Strictly read-only (`gh release list --repo nozinoz/combine-suite-releases --limit 200`). **Zero** remote GitHub releases or tags were modified or deleted.
- **Total Releases Observed:** 90 (89 versioned component releases + 1 `suite-manifest-latest`)

## Active Current Release Tags (Keep)

| Component | Current Latest Tag | Published At (UTC) |
|---|---|---|
| `decks` | `decks-v2.0.9` | `2026-12-17T03:37:50Z` |
| `crate` | `crate-v0.4.24` | `2026-12-17T03:38:01Z` |
| `console` | `console-v0.4.0` | `2026-12-17T03:38:10Z` |
| `link` | `link-v0.2.0` | `2026-12-17T03:38:19Z` |
| `kit` | `kit-v0.2.0` | `2026-12-17T03:38:28Z` |
| `trellis` | `trellis-v0.2.0` | `2026-12-17T03:38:35Z` |
| `assist` | `assist-v0.2.0` | `2026-12-17T03:38:42Z` |
| `synth` | `synth-v0.1.0` | `2026-12-17T03:38:49Z` |
| `package-manager` | `package-manager-v0.4.0` | `2026-12-17T03:38:56Z` |
| `manifest` | `suite-manifest-latest` | `2026-12-17T01:34:14Z` |

## Superseded Historical Tags (80 Older Tags — Read-Only Inventory)

| Component | Total | Latest | Older Superseded Tags |
|---|---:|---|---|
| `crate` | 33 | `crate-v0.4.24` | `crate-v0.4.23` .. `crate-v0.4.0`, `crate-v0.3.0`, `crate-v0.2.1`, `crate-v0.2.0`, `crate-v0.1.1`, `crate-v0.1.0`, `crate-v0.0.3`, `crate-v0.0.2`, `crate-v0.0.1` (32 tags) |
| `decks` | 20 | `decks-v2.0.9` | `decks-v2.0.8` .. `decks-v2.0.0`, `decks-v1.5.1`, `decks-v1.5.0`, `decks-v1.4.1`, `decks-v1.4.0`, `decks-v1.3.3` .. `decks-v1.3.0`, `decks-v1.2.1`, `decks-v1.2.0` (19 tags) |
| `package-manager` | 18 | `package-manager-v0.4.0` | `package-manager-v0.3.9` .. `package-manager-v0.3.0`, `package-manager-v0.2.3` .. `package-manager-v0.2.0`, `package-manager-v0.1.2` .. `package-manager-v0.1.0` (17 tags) |
| `console` | 7 | `console-v0.4.0` | `console-v0.3.3`, `console-v0.3.2`, `console-v0.3.1`, `console-v0.3.0`, `console-v0.2.0`, `console-v0.1.0` (6 tags) |
| `link` | 4 | `link-v0.2.0` | `link-v0.1.2`, `link-v0.1.1`, `link-v0.1.0` (3 tags) |
| `assist` | 2 | `assist-v0.2.0` | `assist-v0.1.0` (1 tag) |
| `kit` | 2 | `kit-v0.2.0` | `kit-v0.1.0` (1 tag) |
| `trellis` | 2 | `trellis-v0.2.0` | `trellis-v0.1.0` (1 tag) |
| `synth` | 1 | `synth-v0.1.0` | *(none)* (0 tags) |

## Local Disk Cleanup Executed (`tools/audit-legacy-cleanup.ps1`)

- Local stale release ZIPs in `C:\DEV\COMBINE\target\release` and `C:\DEV\COMBINE\apps\decks\runs` were audited with `-DryRun -KeepLatest 1` and pruned via `-PruneZips -KeepLatest 1`.
- **Preserved locally (9 ZIPs):** `assist-v0.2.0-win64.zip`, `combine-package-manager-v0.4.0-windows-x64.zip`, `console-v0.4.0-win64.zip`, `crate-v0.4.24-win64.zip`, `decks-v2.0.9-win64.zip`, `kit-v0.2.0-win64.zip`, `link-v0.2.0-win64.zip`, `synth-v0.1.0-win64.zip`, `trellis-v0.2.0-win64.zip`.
- **Pruned locally:** 64 older superseded ZIPs (1.12 GB reclaimed). `C:\HvCapture\dev1-hold`, `C:\Claude\Combine\code`, git branches, and remote GitHub releases were not modified.

## Remote Retention Notes

1. `tools/publish-component.ps1` refuses to overwrite existing tags, so historical tags prevent SemVer collision.
2. Any future remote pruning of early `v0.0.x`/`v0.1.x` pre-integration tags should preserve at least the latest release plus `N-1` rollback tag per component and never delete tags referenced by active `suite-manifest-latest` or user rollback caches.
