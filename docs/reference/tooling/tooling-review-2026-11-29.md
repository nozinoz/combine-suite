# Tooling review, 29 Nov 2026

Scout report to Strategy. Neutral: what each thing is, what it costs or saves. No verdicts; the user decides. Nothing installed, removed, authorised or run.
Outcomes judged: **T** token efficiency, **Q** coding quality, **D** delivery, **V** visual appeal.
Cost note: every enabled plugin adds its skill/agent names and descriptions to every chat's start-up context (visible now: ~150 skill lines, ~50 agent types, ~1000 deferred tool names). Fewer enabled = smaller start-up prompt in every one of the many chats.

## 1. What he has now

### A. Local Claude Code plugins (`~/.claude/settings.json`, enabled)
| Plugin | Does | Cost / saves |
|---|---|---|
| superpowers 7.0.2 | brainstorm, plans, TDD, debugging, worktree, review skills; injects a long "check skills first" text at each session start | Q, D up; T down (start text + skill detours on small tasks) |
| ponytail 5.3.3 (new 28 Nov) | "smallest change" coding mode, start hook, audit/debt skills | T up (shorter diffs and replies), Q neutral; small start text |
| unslop (new) | strips AI-style filler from prose | T slightly up on writing; little for code |
| egm 0.1.1 (new, Google elephant-goldfish) | 9 review agents (structural, style, design, zoom-out...) for docs/specs | Q for specs; agents run in parallel = high token burn per use |
| diagram-design (project Gold-PDNS only, 32 MB) | diagram skills | V; not enabled for Harvesta |

Cached but not in enabledPlugins (old project-scope installs from July, other projects): claude-code-setup, code-review, commit-commands, frontend-design, hookify, security-guidance, typescript-lsp. Not active here.

### B. claude.ai account plugins (all enabled)
typescript-lsp, pyright-lsp, security-guidance, claude-code-setup, **agentforce-adlc** (Salesforce), **adobe-for-creativity**, **small-business** (Shopify, Gmail, QuickBooks, Gusto, HubSpot... ~45 skills), **operations**, **design**, **product-management**, cowork-plugin-management.
- Relevant to Harvesta delivery: product-management (roadmap, spec, competitive-brief, sprint), design (critique, handoff, accessibility), security-guidance.
- No Rust language support among them (typescript/pyright only; no Rust code in repo).
- Large unrelated skill lists (small-business, agentforce, operations) load into every chat's start-up.

### C. Connectors
Connected: Adobe for creativity, Claude Docs, CometChat, Excalidraw, Figma, Gmail, Google Calendar, Google Drive, Notion, Supabase, v0, Vercel, Xero, visualize.
Listed but **not authorised** (dead weight until sign-in): Asana, Atlassian (x2), Amplitude (x2), ClickUp, Figma (plugin copy), Fireflies, Intercom, Linear, Pendo, Similarweb, Airwallex, Apollo, Canva, Clay, DocuSign, Emergent, Expensify, Gusto, HubSpot, Mailchimp, QuickBooks, monday, MYOB, Notion (plugin copy), PayPal, Ramp, RingEx, +13 more. They come bundled with the small-business / operations / product-management plugins; removing the plugin removes them.
Connected but with no visible Harvesta use: CometChat, Supabase, Vercel, v0, Xero, Gmail, Calendar, Drive (Drive/Gmail/Calendar are also duplicated inside small-business).

### D. Local MCP servers / skills (this app)
playwright, context7, computer-use, claude-in-chrome, built-in browser, scheduled-tasks, terminal, **rea** (reverse engineering; project uses it), **figcraft / pdfcraft / wordcraft** (ArtCraft's own; figcraft used for `reference/design`). pdfcraft alone adds ~280 tool names to the deferred list. User skills: find-skills, reverse-engineer-anything, synced. Also SuperClaude `/sc:*` (30 skills) and `sprint-rules.md` (18 lines) in the project `.claude`.
No project-level `settings.json` or `.mcp.json` found in Harvesta.

## 2. What Claude offers (catalogue, SearchPlugins and local marketplace)
Official marketplace folder (already on disk) includes, relevant to a Rust app and multi-chat delivery:
- **rust-analyzer-lsp**: compiler diagnostics and navigation for .rs files; plugin is only a wrapper, needs `rust-analyzer` installed (rustup component). One Windows 11 issue report ("no LSP server for .rs"), unverified. Q up, T up (fewer build-fix loops); first use of rust-analyzer on a big workspace is CPU/RAM heavy (matters on Yoga/mini PC).
- **code-simplifier**, **code-review** (also built-in `/code-review`), **pr-review-toolkit**, **feature-dev**, **commit-commands**, **hookify** (turn rules like "never --help on exe" into hooks), **claude-md-management**, **session-report**, **mcp-server-dev**, **plugin-dev**, **ralph-loop**.
- MCP in the same folder: **github**, **context7** (docs lookup; already present as server), **serena** (symbol-level code navigation, can cut tokens on large repos), **playwright** (present).
- Catalogue (community, Anthropic Directory): **Rust CLI Skills** (16 Rust skills: performance, concurrency, memory, testing, errors; CLI-oriented, community, v1.0.1), **claude-code-review-council** (6-reviewer, community, privileged), **mana** (PR/ticket skills, community). Anthropic's own `code-review` plugin is also listed.
- Nothing found for realtime-audio/DSP specifically.
- Built-in: `/code-review`, `/simplify`, `/security-review`, `/loop`, `/schedule`, `/steward` already ship with the app (no install).

## 3. Industry (public pages only; vendor listicles, treat rankings with caution)
| Item | What | Maintenance (as seen) |
|---|---|---|
| RTK (rtk-ai/rtk) | Rust single-binary proxy that compresses CLI output (cargo, git, test logs) before Claude reads it; claims 60-90% fewer tokens (own claim, unverified). Highest fit for `cargo build/test` noise. | Active repo; sources disagree on version (0.28 vs 0.42) and licence line; many forks. Name clash with crate `rtk` on crates.io. Needs a binary download, so not run by me. |
| rust-analyzer-lsp | see section 2 | Official plugin; third-party report of Windows issue |
| context7 | current library docs (egui/cpal/rusqlite etc.) | Already installed; maintained |
| serena | LSP-based code search MCP | Maintained; in official folder |
| GitHub MCP | PR/issue access | Official; `gh` CLI already does this |
| Roundup advice | "a server that duplicates a built-in tool is a net loss to context"; ~100 of 9,000+ plugins are production-ready | Opinion pieces |

Unchecked: current star counts, release dates and licence files (search snippets only; no pages opened). Sent to Strategy as open items, not facts.

## 4. Summary table (for the user to vet)
| Item | T | Q | D | V | Note |
|---|---|---|---|---|---|
| ponytail | + | = | = | | installed |
| superpowers | - | + | + | | installed; start text heavy |
| unslop | + | | | | installed; prose only |
| egm | - | + (specs) | = | | installed; parallel agents costly |
| small-business, operations, agentforce, adobe plugins | - | | | | no Harvesta use; biggest start-up bloat |
| product-management, design | - | | + | + | partly relevant |
| 26+ unauthorised connectors | - | | | | inert, only names listed |
| Gmail/Drive/Calendar/Notion/Supabase/Vercel/v0/Xero/CometChat | - | | | | no Harvesta use |
| diagram-design (other project) | | | | + | not in Harvesta |
| rust-analyzer-lsp (add) | + | + | + | | needs rust-analyzer; check heavy on small laptops |
| RTK (add) | + | | | | external binary |
| serena (add) | + | + | | | extra server |
| hookify (add) | + | + | | | rules as hooks |
| Rust CLI Skills (add) | - | + | | | community, CLI-focused |
| figcraft / pdfcraft / wordcraft | - | | | + | pdfcraft ~280 tool names; figcraft used for design |

## 5. Open items
- Verify RTK licence/version and Windows support from its releases page before any install.
- Check whether `enabledPlugins` for the claude.ai-side plugins can be set per project (so small-business etc. do not load in Harvesta chats). Not tested.
- No token measurement taken; "T" columns are estimates from list size, not meter readings.

## RTK verification, 29 Nov
Source: GitHub API and repo files for rtk-ai/rtk (README, LICENSE, engine/LICENSE, Cargo.toml, releases, issues) and the crates.io API, all read 29 Nov. The rtk-ai.app docs site was not opened. Nothing downloaded, installed or run.

1. **Licence.** Two licences, not one. Root `LICENSE` = Apache-2.0 (Copyright 2026 RTK AI Labs), covering the `rtk` CLI. But `Cargo.toml` and README state the shipped `rtk` binary links `rtk-engine` (`engine/`), which is **BUSL-1.1** (Licensor RTK AI Labs; Change Date 2030-09-09, then Apache-2.0). Its Additional Use Grant: production use without charge, including as part of the `rtk` binary and the `rtk-proxy` daemon; it does not permit offering the engine or a derivative to third parties as a paid or hosted product or service. Releases ship three downloads: `rtk` (Apache + BUSL engine), `rtk-oss` (Apache-2.0 only, no engine, same binary name so not installable together), `rtk-proxy` (BUSL-1.1, separate daemon, optional). No Harvesta-specific reading given.
2. **Version.** Latest stable release: **v1.2.1, 19 Nov 2026** (GitHub "latest"). Newest tags are pre-releases `dev-1.3.0-rc.699` (29 Nov 01:34 UTC, several per day). The 0.28 / 0.42 / 0.49 figures seen earlier were old READMEs, an index, and the version string inside the dev builds; the repo is on 1.x.
3. **Windows.** Yes: `rtk-x86_64-pc-windows-msvc.zip` (also `rtk-oss-...` and `rtk-proxy-...`) in v1.2.1. README and INSTALL.md give `winget install rtk-ai.rtk` for Windows. No statement found that it is tested on Windows 11 specifically. 51 open issues have "windows" in the title, e.g. #1248 PowerShell compatibility gaps (Apr), #1319 Claude Code PowerShell hook compatibility (open, last updated 13 Nov), #4824 mixed path separators in `rtk find`, #5312 Codex sandbox "Access is denied" after winget upgrade (27 Nov). Claude Code's hook install is `rtk init -g`; whether it works under this app's PowerShell/Bash setup is not established by the pages.
4. **Maintenance.** Last commit 29 Nov 2026 01:16 UTC (merge of PR #4906). Last stable release 19 Nov; dev pre-releases daily. Repo created 22 Jan 2026, not archived, ~88,100 stars. Open issues: **953** (issues only); GitHub's combined figure with open PRs is 1,735.
5. **How it hooks in.** A hook, not a proxy by default: `rtk init -g` registers a Claude Code hook that rewrites shell commands (`git status` becomes `rtk git status`), so the agent reads the compressed output. For `cargo test` it shows failures only with passing tests collapsed; `cargo clippy` grouped by rule and file; `cargo build` is in the 100+ commands list. Built-in tools (Read, Grep, Glob) are not touched. `rtk bypass` runs a command unfiltered; cut output points to a recall command. Optional `rtk-proxy` daemon compresses API traffic (BUSL). Optional "pipelines" can rewrite commands and call other models; README says to read a pipeline file before installing. Telemetry stated as off by default. README also shows a periodic "RTK Pro" hint (can be disabled).
   **The 60-90% claim:** measured by the project itself (`rtk gain` counts tokens as bytes/4; README says a 90% cut in command output is not a 90% cut in cost; demo shows 93.3% on a 2-command session; the best pipeline's "20.2% total cost" is "in its author's benchmark"). No independent measurement found.
6. **Name clash.** Confirmed distinct. crates.io `rtk` is "The CLI for Rust Type Kit" (repo reachingforthejack/rtk, version 0.1.0, June 2025). rtk-ai/rtk is a different project; its README warns of the clash and says `rtk gain` must show the savings dashboard. Install route per README: winget, release zip, or `cargo install --git <url> rtk` (names the package; a bare `cargo install --git` fails). Never `cargo install rtk` from crates.io.

Could not settle: Windows 11 test statement (docs site not read), independent benchmarks, whether the hook works with this app's shell.

### RTK under PowerShell (read-only check, 29 Nov)
Source: issues #1319 and #1248 and comments on rtk-ai/rtk. Not run or tested here; this app's own PowerShell tool was not exercised.
- Claude Code on Windows can send shell calls as tool `PowerShell` (default in the Desktop app, per a 12 Aug report). `rtk init -g` registers its hook with matcher `"Bash"` only, so PowerShell calls are not rewritten (reports on 0.45.0 and again on 1.2.0, 13 Nov).
- Reporters say the hook command `rtk hook claude` itself rewrites a `PowerShell` payload correctly (it ignores `tool_name`); setting the matcher to `"Bash|PowerShell"` is the reported workaround. Reporter-tested, not verified by me.
- Reported catch: re-running `rtk init` resets the matcher to `"Bash"` (still present in 1.2.0), silently dropping PowerShell coverage.
- Separate: RTK resolves real executables, so PowerShell aliases like `ls`/`dir` fail under `rtk` (#1248, open). cargo/git are real executables, so unaffected.
- Issue #1319 (first-class PowerShell support) still open. Whether this app's session uses the Bash or PowerShell tool for cargo was not checked.

## hookify evaluation, 29 Nov
Source: hookify files already in `~/.claude/plugins/cache/claude-plugins-official/hookify` (README, `hooks/hooks.json`, `core/rule_engine.py`, `core/config_loader.py`; copies 0.1.1 and "unknown" identical in the engine). Read only; not enabled in settings, nothing installed or run.

**How it works.** Rules are markdown files `.claude/hookify.<name>.local.md` (regex on a field, `action: warn|block`). Four Python hooks (PreToolUse, PostToolUse, Stop, UserPromptSubmit), launched as `python3 ...`. A block returns `permissionDecision: deny` with the rule's message.
**Facts that matter here (from the code):**
- Rules load from `.claude/` relative to the **current working directory** only: each worktree/chat folder needs its own copy of the rule files (or they must be committed there).
- The command field is read **only when `tool_name == 'Bash'`**; `event: bash` matches Bash only. A `PowerShell` tool call yields no command text, so command rules do not see it (a `tool_matcher` override exists, but the field extraction is the limit). This app's sessions here run PowerShell as a primary shell.
- File rules (`event: file`) read `file_path` for Edit, Write, MultiEdit only; not NotebookEdit, not shell writes.
- Hook errors always exit 0 (fail open): a missing `python3` or a bug silently allows everything. `python3.exe` on this machine is a WindowsApps alias (a real Python 3.13 is also present); not tested.
- Hooks time out at 10 s; each tool call spawns Python (small latency and CPU on the Yoga / mini PC).
- Regex only: no knowledge of relative paths, `..`, forward/back-slash variants, or drive aliases unless the regex covers them.

| Rule | Can a hookify rule catch it? | Tool | False-block cost |
|---|---|---|---|
| Never `--help` on the Harvesta exe (use `--build-info`) | Yes if the call is Bash: regex like `harvesta[^\s]*\.exe\s+(--help\|-h)`. Not if issued via PowerShell tool. | Bash only | Low: blocks a help call on any tool named harvesta*.exe; agent retries with `--build-info`. |
| Every cargo command via `with-build-slot.ps1` | Partly: regex "`cargo ` not preceded by `with-build-slot`" (negative lookbehind; hookify has no "unless" operator beyond regex). PowerShell calls not seen. | Bash only (PowerShell invisible) | Medium: false blocks on `cargo --version`, `cargo` inside quoted text/commit messages, `git commit -m "cargo ..."`; blocks wasted turns on the mini PC if too broad. |
| `--features asio,stems` on rc/release builds | Weak: needs "cargo build --release" without the flag; can't know it is an rc/release build. Warn better than block. | Bash only | Medium-high if blocking: every dev `--release` build (perf tests) blocked; warn costs a message. |
| No edits under `C:\Claude\ArtCraft\Harvesta\reference\` | Yes for Edit/Write/MultiEdit via `file_path` regex (`ArtCraft[\/]Harvesta[\/]reference[\/]`). Not for shell writes (Set-Content, `>`), not for relative paths. | file event (Edit/Write/MultiEdit) | Low-medium: also blocks legitimate `reference\` work in other repos with the same folder name unless path is anchored; `reference/brand` and `reference/design` are in current use (figcraft writes there). |
| Never touch music folders | Partial: path regex on Edit/Write only; deletes/moves happen through shell (PowerShell) and are not seen. | file event; Bash only for shell | High if blocking broadly (reads of music paths for analysis/tests blocked; read is fine under the rule but regex can't tell read from write). |

**Not hookify (facts only):** Claude Code's own `settings.json` supports PreToolUse hooks with a matcher that can name `PowerShell` (per the RTK issues, the tool name is `PowerShell`) and `permissions.deny` rules for paths and commands, which need no Python. Whether deny rules cover shell-written music-folder changes was not checked. These are alternatives to read, not a recommendation.
**Not verified:** actual behaviour of any rule (nothing run); which shell tool each Harvesta agent uses for cargo.
