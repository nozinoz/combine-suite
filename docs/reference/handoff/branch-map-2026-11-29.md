# Branch map, 29 Nov 2026 (written before the chat restructure)

Archiving a chat does not delete its branch or worktree. Everything below still exists.
Harvesta has ~140 local branches; most are throwaway integration/test branches (`int*`, `*-tmp`,
`*-testbuild`, `backup-*`, `exp-*`, `scratch-*`). Only the live ones are listed here.

## Harvesta — C:\Claude\ArtCraft\Harvesta

| Branch | Commits not in main | What it is |
|---|---|---|
| `release-1.1.1` | 65 | **1.1.1 candidate 4, tip 92454913** — passed; awaiting the user's publish yes |
| `v0.5` | 953 | the branch this checkout sits on |
| `v1.2-dynamic-grid` | 21 | DEV2 worktree `hv020-remix-decks-d16fec` |
| `v1.2-similar` | 8 | DEV3 worktree `hv091-pioneer-hv083-bbf88c` |
| `hv237-dj-lid-usb` | 7 | **HV-237, v1.2.0 work, owned by the Factory.** DJ power mode ticks Lid and USB by default, charger side only; apply moment behind `dj_apply_moment`. Written test-first 26 Nov 12:39–12:56; touches `djmode.rs`, `app.rs`, `ui_firstrun.rs`, `ui_prefs2.rs`, CHANGELOG. Sat in DEV4's worktree `hv059-fx-fit-eb27a4` but is earlier work, not DEV4's. **Never confirmed to compile** (2c040d1d says "not compiled yet"); needs a build and a clean full suite before it goes anywhere |
| `hv254-test-lock` | 22 | DEV5 worktree `hv064-pixel-gaps-1f0dfd` (untracked `target-shots/` there, screenshots only) |
| `v1.2-integration` | 12 | 1.2 integration |
| `v1.2-metadata` | 14 | |
| `v1.2-downbeat` | 14 | |
| `v1.2-audit` | 11 | |
| `v1.2-phone` | 9 | HV-170 guest phone app |
| `v1.2-readahead` | 7 | |
| `hv251-screenshot` | 20 | |
| `hv244-inst` / `hv244-logo2` | 19 / 15 | installer and logo work |
| `v1.3-sdk-spec` | 6 | |
| `v2-spikes` | 4 | |

## Combine — C:\Claude\Combine\code

Several checkouts of the same repo, each on its own branch:

| Folder | Branch | State |
|---|---|---|
| `crate` | `crate-0-0-1` | 26 commits — **Crate 0.0.1**, tone test passed |
| `combine-s3` | `c4-schema6` | DEV4's unmerged schema 6 work (e653639) |
| `combine-rb` | `rb-xml-reader` | DEV4: merged locally at 8e3c236 |
| `combine` | `t2-edits-s6` | |

`combine-api-*` folders are not git repos.

## Still to do with branches

- Nothing is lost by archiving. No branch is deleted by this restructure.
- The 7 old `t2-api-types` branches the user agreed to delete are still pending his go-ahead.
- `hv237-dj-lid-usb` is settled (see above): HV-237 for 1.2, Packaging's to schedule. Not a question for the user.
