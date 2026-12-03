# Release Gate handoff, 2026-11-29

Written for the successor of the Release Gate session (local_36464e59…). Facts are from git and the tool output at the time of writing. Nothing here is committed or pushed.

## 1. Where 1.1.1 stands

- **1.1.0 is published.** Release v1.1 on nozinoz/harvesta-releases (assets `Harvesta-Setup-v1.1.exe`, `harvesta-latest.txt`). Tag v1.1 = 96cdf3e9. Main commit "CHANGELOG: v1.1 released" = 3970b4ec, pushed.
- **1.1.1 was prepared, not published.** Candidate was c94a07c5 (worktree `C:\Claude\ArtCraft\wt-rel111`, branch release-1.1.1). Exe `C:\HvCapture\rel111-final3\harvesta_pro.exe`, sha256 5609cdc7ee7bd904707bb9e8efb43358d2c94a93b9c417a44aa014f52cdb7554.
- **Dry run passed** on c94a07c5 (`release.ps1 -DryRun -Exe …`). Output in `wt-rel111\runs\release-v1.1.1\`. No tag, no push.
- **Strategy says the tip is now 92454913.** I have NOT checked that commit. Redo the dry run and the build-info check against 92454913 and the exe that matches it before any publish. The sha above is for c94a07c5 only.

**Added by Strategy, 29 Nov — candidate 4, verified:**
- **Tip 92454913, exe `C:\HvCapture\rel111-final4\harvesta_pro.exe`**, sha256 `3b63419ce9d7ceae621cb785e86b3ba13e20e79d0fcd9edc2b02b44e332f8439`, 59,790,490 B. `--build-info`: `version=1.1.1 asio=on stems=on test_build=no commit=92454913 dirty=no`. The same bytes are also at `C:\Harvesta-portable\harvesta_pro.exe` and `C:\HvCapture\mt\rel111d\harvesta_pro.exe`.
- **`rel111-final3` (sha 5609cdc7…, 59,811,000 B) is candidate 3 and must never be published.** The two folder names differ by one character. On 29 Nov the successor was sent to `final3` by the line above, hashed it, found the mismatch and stopped — the sha check is the only thing between us and publishing the wrong binary. Always hash before the dry run.
- Dry run at 92454913 with `-Exe …rel111-final4\harvesta_pro.exe`: **clean**. Main fast-forwards (3970b4ec is an ancestor, 65 commits). Nothing published, tagged or pushed.
- **Known gaps:** the `## v1.1.1` CHANGELOG section does not mention the Preferences window, Maximizer Ceiling/Release, the Loop Recorder folder, the Welcome page fit, the heat-guard row, or the Input Routing/External Sync hints. Commit 414700d9 is marked "prepared, not yet compiled or run"; confirm the gate covered it.
- **Strategy confirmed the gap, 29 Nov, and it is still open.** The `## v1.1.1` section has 7 bullets: heat guard, two artist renames, the logo, the header/title, the mouse wheel over Preferences, and Setup Keep/Start fresh. Missing and user-visible: Preferences as its own resizable window (HV-258, 274-276), Maximizer Ceiling/Release (HV-261), the Loop Recorder folder (HV-262), the bottom bar no longer cut off (HV-278), the controllers now listed (HV-279), and the health-log line (HV-250a). Several of those are fixes the user reported himself, so the published notes would understate what he gets. release.ps1 builds the release notes from this section, so the notes ship incomplete unless it is addressed. Editing CHANGELOG.md moves the tip off 92454913 and invalidates the exe's `commit=` — so this is the user's call, not a quiet fix.

## 2. Publish procedure (only after Strategy's explicit yes)

1. Main freeze: confirm origin/main is still the expected sha (3970b4ec at last check). If it moved, stop and report.
2. In `C:\Claude\ArtCraft\Harvesta-rc58` (clean, branch main): `git merge --ff-only <candidate tip>`. Check `--build-info` on the exe shows `commit=<tip>`, `dirty=no`.
3. Dry run first: `.\tools\release.ps1 -DryRun -Exe <exe>`. Validate label and notes against the CHANGELOG section.
4. Real run: `.\tools\release.ps1 -Exe <exe>` from the same clean main worktree. It tags vX.Y, pushes the tag, creates the release on nozinoz/harvesta-releases, writes `harvesta-latest.txt`, commits and pushes "CHANGELOG: vX.Y released".
5. Verify: release page, asset names, feed file version/sha/size, tag sha, main sha.
6. Report main sha, tag sha and release URL to Packaging and Strategy.

Refusals the script enforces: dirty tree, existing tag, exe without asio/stems, exe commit not equal to HEAD.

## 3. What only this session knows

- The 1.1.0 run took the exe at `C:\HvCapture\rel110e\` and needed `-Exe` (the default build path was not used).
- release.ps1 writes its dry-run output inside the repo's `runs\` folder. That is local output, not a commit.
- The keep rule after 1.1.0 kept v1.1, v1.0.2 and models, and deleted nothing. Pruning needs the user's OK.
- Strategy has told me to act only on the user's explicit yes, relayed by Strategy. Do not publish on any other message.

## 4. First three things the successor must do

1. Check origin/main and tags (`git ls-remote origin refs/heads/main refs/tags/*`). Confirm 3970b4ec still holds, and whether the 1.1.1 tip 92454913 is in the repo.
2. Re-run the dry run for the current candidate tip and record its build-info and exe sha. Do not reuse the c94a07c5 result.
3. Ask Strategy whether the CHANGELOG gaps and commit 414700d9 must be fixed before publish, and wait for the explicit yes before any tag, push or release.
