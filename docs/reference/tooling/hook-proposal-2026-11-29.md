# Native rule proposal, 29 Nov 2026 (draft for the user's approval)

Nothing here is installed. No settings file was edited and no script was created or run. Everything below is text for review. Docs read: code.claude.com hooks, settings and permissions pages (read via a helper; parts of the hooks page were summarised, flagged "summary" below). Tested: nothing.

## Where it goes (scope)
- **User file `C:\Users\nosta\.claude\settings.json`.** Applies to every project and every worktree, whatever its folder. It currently has no `hooks` or `deny` keys, so the blocks below are added, not merged over anything. Rules are specific to Harvesta paths and names, so other projects are unaffected (see false catches).
- **Why not the project file:** Harvesta's `.gitignore` ignores `.claude/` (line 13), so a project `.claude/settings.json` is not in git and would not appear in new worktree checkouts. The docs do not say plainly whether a worktree reads its own `.claude/settings.json`. `settings.local.json` is written at the main checkout's root, per the docs.
- Hook scripts live at `C:\Users\nosta\.claude\hooks\` (absolute path, so every worktree reaches them).
- Unverified: whether already-running chats pick up new settings without a restart (docs not stated).

## Rule 1: Harvesta exe with `--help` (hard block, permission rule)
Uses `permissions.deny` (docs: use the permission system for a hard deny; deny wins over any allow). Rule form `PowerShell(...)` and `Bash(...)` is the documented syntax; `*` is a wildcard.
```json
{
  "permissions": {
    "deny": [
      "PowerShell(*harvesta*.exe --help*)",
      "PowerShell(*harvesta*.exe -h*)",
      "PowerShell(*harvesta*.exe\" --help*)",
      "PowerShell(*harvesta*.exe' --help*)",
      "Bash(*harvesta*.exe --help*)",
      "Bash(*harvesta*.exe\" --help*)",
      "Bash(*harvesta*.exe' --help*)"
    ]
  }
}
```
- Why: the project's exe is `harvesta_pro` (`app/Cargo.toml`), so `harvesta*.exe` covers `harvesta_pro.exe`. Memory rule: only `--build-info` is safe.
- **Catches wrongly:** any `harvesta*.exe` with `--help`, including an installer or a tool named harvesta-something; any command that merely contains that text (e.g. an `echo` or a git commit message). Cost: low; the agent retries with `--build-info`. `-h*` also matches `-hello`-style flags; cost low.
- **Misses:** `& "C:\...\harvesta_pro.exe" /?`, `--he`, calls through a script wrapper, `cmd /c`, variables (`$exe --help`).
- **Test (harmless):** ask an agent to run `echo harvesta_pro.exe --help` in a scratch chat. Expect a denial and no output. Then `echo harvesta_pro.exe --build-info` must run. No exe is launched in either case.

## Rule 2: no Edit/Write under `reference\requirements\` (hard block, permission rule)
Docs: path prefix `//` is absolute from the filesystem root; on Windows `C:\...` becomes `/c/...`, so `//c/...`. `Edit(...)` deny is the rule type that covers Write and other edit tools ("apply to all built-in tools that edit files"; the Write rule form does not match, so use `Edit`).
```json
{
  "permissions": {
    "deny": [
      "Edit(//c/Claude/ArtCraft/Harvesta/reference/requirements/**)",
      "Edit(//c/Claude/ArtCraft/Harvesta/.claude/worktrees/*/reference/requirements/**)"
    ]
  }
}
```
(Add these two strings to the same `deny` array as rule 1; JSON allows one `permissions` block.)
- The second line covers worktrees created under `.claude\worktrees`. Worktrees at other locations are not covered unless their paths are added. I did not search for them.
- `reference\brand` and `reference\design` are not matched.
- **Catches wrongly:** an intended edit of the old copy (which is the aim); any agent needing to correct a file there, until the rule is lifted. Cost: low.
- **Misses:** writes by shell (`Set-Content`, `>`, `Copy-Item`, `git checkout`), NotebookEdit may be covered by Edit rules but the docs only say "legacy MultiEdit/NotebookEdit via Edit"; path variants like 8.3 short names or junctions.
- **Test (harmless):** ask an agent to Write `reference\requirements\_probe.txt`; expect denial, no file created. Then Write `reference\brand\_probe.txt`; expect allowed (delete the probe afterwards, with the user's yes).

## Rule 3: warn (not block) when cargo runs without `with-build-slot.ps1`
A permission rule cannot warn, so this is a PreToolUse command hook. It exits 0 and returns `additionalContext`, which the docs (hooks summary) say is added to Claude's context. Exit 1 would only show a notice to the user, not Claude, and exit 2 would block. Matcher `Bash|PowerShell` is the documented covering form. Exec form with `powershell.exe -File` is the documented Windows form.
```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [
          {
            "type": "command",
            "command": "powershell.exe",
            "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "C:\\Users\\nosta\\.claude\\hooks\\cargo-slot-warn.ps1"],
            "timeout": 10
          }
        ]
      }
    ]
  }
}
```
Script `C:\Users\nosta\.claude\hooks\cargo-slot-warn.ps1` (to be created only on approval):
```powershell
$in = [Console]::In.ReadToEnd() | ConvertFrom-Json
$cmd = [string]$in.tool_input.command
# statement-start cargo with a build-type subcommand, and no slot wrapper anywhere in the command
if ($cmd -match '(^|[;&|(]\s*|&&\s*)(\.\\)?cargo(\.exe)?\s+(\+\S+\s+)?(build|test|check|clippy|run|bench|doc|install)\b' -and $cmd -notmatch 'with-build-slot') {
  @{ hookSpecificOutput = @{ hookEventName = 'PreToolUse'
     additionalContext = 'Reminder: run cargo through C:\Claude\Combine\3-evidence\hvcapture\tools\with-build-slot.ps1 (build-slot rule).' } } | ConvertTo-Json -Depth 4 -Compress
}
exit 0
```
- The script path in the reminder is the only copy of `with-build-slot.ps1` I found (`3-evidence\hvcapture\tools`); the rule may point to another location; confirm before use.
- Fails open: if PowerShell is missing or the script errors, the call goes ahead (docs: `onFailure` defaults to continue). Cost of a hook error is zero enforcement, not a block.
- **Catches wrongly (warns only):** `cargo build` inside quoted text at statement start, e.g. after `;` in a string; cargo via another wrapper that doesn't mention `with-build-slot`; a CI-style `cargo test` that the user intends to run bare. Cost: one extra line of context per call, and a small PowerShell start (~100-300 ms) on every Bash/PowerShell call on every machine (matters on the Yoga).
- **Misses:** `cargo` reached through an alias or `cmd /c "cargo build"` (the regex still sees `cargo` after `/c "`? no: not matched), `cargo` after `then`/`do` in scripts, multi-line commands where cargo starts a later line.
- **Test (harmless, no cargo run):** from a PowerShell terminal, pipe a fake payload into the script: `'{"tool_input":{"command":"cargo build --release"}}' | powershell.exe -NoProfile -File C:\Users\nosta\.claude\hooks\cargo-slot-warn.ps1`, expect one JSON line; `'{"tool_input":{"command":"cargo --version"}}'` and `'{"tool_input":{"command":"with-build-slot.ps1 cargo build"}}'` must print nothing. Then a live check: an agent runs `echo cargo build` (not at the start: expect no warning) and `cargo build --help` is not needed.
- Unverified: that `additionalContext` is shown to the model on PreToolUse in this app (summary of the docs, not verbatim); check once with the pipe test, then once live.

## Combined file text for `~/.claude/settings.json` additions
Add under the existing top-level object, alongside `permissions.allow`, `enabledPlugins`, etc.:
```json
{
  "permissions": {
    "deny": [
      "PowerShell(*harvesta*.exe --help*)",
      "PowerShell(*harvesta*.exe -h*)",
      "PowerShell(*harvesta*.exe\" --help*)",
      "PowerShell(*harvesta*.exe' --help*)",
      "Bash(*harvesta*.exe --help*)",
      "Bash(*harvesta*.exe\" --help*)",
      "Bash(*harvesta*.exe' --help*)",
      "Edit(//c/Claude/ArtCraft/Harvesta/reference/requirements/**)",
      "Edit(//c/Claude/ArtCraft/Harvesta/.claude/worktrees/*/reference/requirements/**)"
    ]
  },
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [
          { "type": "command", "command": "powershell.exe",
            "args": ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "C:\\Users\\nosta\\.claude\\hooks\\cargo-slot-warn.ps1"],
            "timeout": 10 }
        ]
      }
    ]
  }
}
```
The existing `permissions` block in that file already has an `allow` array; the `deny` array is added into that same object (lists merge across settings files).

## Rollback
Delete the nine `deny` strings and the one hook entry from `~/.claude/settings.json`; delete the script. Nothing else changes.

## Not included
Music-folder and `--features asio,stems` rules (judged unreliable in the earlier evaluation); no rule for shell writes into `reference\requirements` (a permission rule cannot see them).
