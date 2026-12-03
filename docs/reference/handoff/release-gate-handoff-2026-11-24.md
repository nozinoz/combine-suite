# Release Gate handoff, 24 Nov 2026

Role: validate finished release packages from Packaging, then publish and verify. Only the Release Gate publishes to the public releases repo nozinoz/harvesta-releases. The gate does not write app code, merge, or edit CHANGELOG or Cargo.toml.

## Release procedure
1. Handoff must carry: version, tag, main commit, tested exe path and sha256, Yoga test evidence, CHANGELOG section, and the user's go-ahead relayed via V2.0 REQ naming the items.
2. Check the label (tag and title) and the description (CHANGELOG bullets), and the content (asset list and sha256 of the exe).
3. Run tools/release.ps1 -Exe <tested exe> from the main worktree (C:\Claude\ArtCraft\Harvesta-rc58), after fast-forwarding it to the release commit. Never from a dirty tree.
4. Re-download every published asset fresh and re-hash; compare with the manifest (harvesta-latest.txt).
5. Report to Packaging. Never run -Prune -Delete; never delete releases, tags or files.

## Current state (24 Nov)
- 1.0.2 is published: tag v1.0.2 on 72b6e57a, sha256 95f99c4e70de23cb7f6982b4be88aa7189f235ed110e43ea659317dae14114b2, Latest.
- `models` pre-release is restored (34 assets, manifest a84fb0dc).
- Tag protection ruleset 27584957 covers v* and models (deletion and non-fast-forward, no bypass).
- 1.1 is HELD. Nothing is pending for the gate.
- Last action: downloaded the published v1.0.2 exe to C:\HvCapture\v102\; sha256 and size matched. Not run, not installed.

## Standing rules
- Keep rule (option A, 20 Nov): keep Latest, the release before it, and the final release of each earlier major line; models, drafts and tags always stay. Prune nothing without a user OK on the exact list, stated as permanent, confirmed via V2.0 REQ.
- 1.1 naming: title and tag message "Harvesta vX.Y"; one Setup asset Harvesta-Setup-vX.Y.exe; manifest url names the Setup; no separate harvesta_pro.exe. Gate check fails if HV-187 is not an ancestor of the release commit, or if no proof exists that a 1.0.2 install updates from the new feed.
- Product name from 1.1: "Harvesta", not "Harvesta PRO". Never rename harvesta-releases or the `models` tag.
- Irreversible actions need a confirmed answer naming exact items via V2.0 REQ. Questions go through Packaging, never to the user directly.
- Never put user contact details in external requests.

## What a handoff to the gate must contain
- Version, tag, main commit (must be the release commit), tested exe path and sha256, CHANGELOG section, Yoga test evidence, user approval quoted via V2.0 REQ naming the items.
- Any 1.0.x handoff must state whether "PRO" stays (user decision). Without it, the gate refuses.
- Models or deletion requests come only with the user's named yes.
