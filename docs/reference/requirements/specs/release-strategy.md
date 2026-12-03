# Release strategy

The user, 16 Nov 2026: "I want to be able to get from here to version 2 and version 3 on the free plan. ... host some of the major versions and then some of the interim releases as well, and the feature releases that we bug fix. I'm dropping some of the older stuff and keeping it very, very simple. I also want to keep the documentation simple too."

## Where

- **Source code:** the private repository `nozinoz/harvesta`.
- **Downloads:** the public repository `nozinoz/harvesta-releases`. One repo, one update feed, no channels.
- **GitHub Free is enough to reach v3:**
  - unlimited private and public repositories;
  - release files up to 2 GiB each, with no total cap and unlimited downloads.
  - Today the app is about 44 MB and the stems model about 0.5 GB. A file that ever passes 2 GiB is split into parts.
- **The stems model** arrives in 1.0.1 as its own download. The app fetches it once and again only when it changes. 1.0 ships on time, with notes saying stems need the model, which comes in 1.0.1 (decided 16 Nov).
- **Nothing to buy.**

## What gets released

| Kind | Example | When |
|---|---|---|
| Major | 2.0, 3.0 | A new generation |
| Feature | 1.1, 1.2 | New features |
| Fix | 1.0.1, 1.1.2 | As soon as a fix passes its checks |

One schedule covers all three. Release candidates may go up as GitHub pre-releases (user, 16 Nov: "Put the latest RC up."): never marked Latest and with no update file, so no installed copy updates to them. Other test builds stay on our own machines.

## What stays online (the keep rule, decided 16 Nov: "Proceed. Your arguments are sound.")

- The **latest fix of each feature release in the current major**, for example 1.0.3, 1.1.2 and 1.2.0.
- The **final release of each older major**, for example the last 1.x once 2.0 is out.
- Everything else is deleted from GitHub when a newer release replaces it. The tags stay in the private source, so nothing is lost.

## Before every release

1. The tests pass, the overnight Yoga run passes, and the user's own checks pass.
2. The build is checked for ASIO and stems (release.ps1 refuses a build without them).
3. A trial run installs on a clean folder, and stems work.
4. Short release notes, in plain English: what's new, what's fixed, known limits.
5. **The user says go.** That covers the publish and any deletions, which are listed first.

## Updates in the app

- **Gig safety:** no download and no automatic install while a deck plays or DJ power mode is on. Gig mode joins this later.
- **Test builds never update themselves.**
- **Downloads** are checked against their fingerprint before installing.
- **Rollback** to the previous version comes in 1.0.1.
- **Unsigned for now:** the notes say so. Signing comes before anyone else gets Harvesta.

## Documentation

- One CHANGELOG, and short release notes per release.
- This page is the whole strategy.
- The code-level detail is in [release-strategy-check-DEV4.md](release-strategy-check-DEV4.md), for developers only.
