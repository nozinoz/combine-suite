# HV-120: tests of the keep rule (tools\release-keep.ps1). Run: powershell -File tools\release-keep.tests.ps1
# Prints "ok: N checks" or throws at the first wrong answer. Reads nothing from GitHub.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-keep.ps1')
$script:n = 0
function Check($cond, $what) { $script:n++; if (-not $cond) { throw "FAILED: $what" } }
function Rel([string]$tag, [switch]$Pre, [switch]$Latest, [switch]$Draft) {
    [pscustomobject]@{ tagName = $tag; isPrerelease = [bool]$Pre; isLatest = [bool]$Latest; isDraft = [bool]$Draft }
}
function Kept($plan) { @($plan | Where-Object Keep | ForEach-Object Tag) -join ' ' }
function Gone($plan) { @($plan | Where-Object { -not $_.Keep } | ForEach-Object Tag) -join ' ' }

# versions read as numbers; a final sorts after its own candidates
Check ((ConvertTo-HvVersion 'v1.0').Key -eq (ConvertTo-HvVersion 'v1.0.0').Key) 'v1.0 is 1.0.0'
Check ((ConvertTo-HvVersion 'v1.0.10').Key -gt (ConvertTo-HvVersion 'v1.0.9').Key) '1.0.10 after 1.0.9'
Check ((ConvertTo-HvVersion 'v1.0').Key -gt (ConvertTo-HvVersion 'v1.0.0-rc.99').Key) 'final after its rc'
Check ((ConvertTo-HvVersion 'v0.5.0-rc.64').Key -gt (ConvertTo-HvVersion 'v0.5.0-rc.9').Key) 'rc.64 after rc.9'
Check ($null -eq (ConvertTo-HvVersion 'nightly')) 'not a version'

# today: only 0.3.1 is final; the RCs are candidates for the next release: nothing goes
$today = @((Rel 'v0.5.0-rc.64' -Pre), (Rel 'v0.5.0-rc.63' -Pre), (Rel 'v0.3.1' -Latest))
$p = Get-HvKeepPlan $today
Check ((Gone $p) -eq '') "today nothing goes: $(Gone $p)"

# 1.0 is out: the RCs go; 0.3.1 stays as the final of major 0; 1.0 is Latest
$p = Get-HvKeepPlan @((Rel 'v1.0' -Latest), (Rel 'v0.5.0-rc.64' -Pre), (Rel 'v0.5.0-rc.60' -Pre), (Rel 'v0.3.1'), (Rel 'v0.3'), (Rel 'v0.2'))
Check ((Kept $p) -eq 'v1.0 v0.3.1') "after 1.0 kept: $(Kept $p)"
Check ((Gone $p) -eq 'v0.5.0-rc.64 v0.5.0-rc.60 v0.3 v0.2') "after 1.0 gone: $(Gone $p)"
Check (($p | Where-Object Tag -eq 'v0.3').Why -match 'v0\.3\.1') 'says what replaced it'

# the keep rule: the Latest, the release just before it, the final of each EARLIER major
$many = @('v1.2', 'v1.1.2', 'v1.1.1', 'v1.1', 'v1.0.3', 'v1.0.2', 'v1.0.1', 'v1.0', 'v0.3.1') | ForEach-Object { Rel $_ }
$p = Get-HvKeepPlan (@($many | Where-Object { $_.tagName -ne 'v1.2' }) + (Rel 'v1.2' -Latest))
Check ((Kept $p) -eq 'v1.2 v1.1.2 v0.3.1') "latest, the one before, the earlier major's final: $(Kept $p)"
Check ((Gone $p) -eq 'v1.1.1 v1.1 v1.0.3 v1.0.2 v1.0.1 v1.0') "the rest goes: $(Gone $p)"
Check (($p | Where-Object Tag -eq 'v1.1.2').Why -match 'rollback') 'the previous is the rollback target'

# the previous release is dropped only after the newer one ran clean about a week
$p = Get-HvKeepPlan (@($many | Where-Object { $_.tagName -ne 'v1.2' }) + (Rel 'v1.2' -Latest)) $true
Check ((Kept $p) -eq 'v1.2 v0.3.1') "after a clean week the previous goes: $(Kept $p)"

# 2.0 ships: the final of 1.x (1.2) stays, as the final of an earlier major, and 1.1.2 is kept as the release before 2.0 only if it IS the previous
$p = Get-HvKeepPlan (@(Rel 'v2.0' -Latest) + $many)
Check ((Kept $p) -eq 'v2.0 v1.2 v0.3.1') "2.0 ships, 1.2 is the previous and the final of 1.x: $(Kept $p)"
$p = Get-HvKeepPlan (@(Rel 'v2.0' -Latest) + $many) $true
Check ((Kept $p) -eq 'v2.0 v1.2 v0.3.1') "a clean week: 1.2 stays as the final of 1.x: $(Kept $p)"
$p = Get-HvKeepPlan (@(Rel 'v2.1' -Latest) + (Rel 'v2.0') + $many)
Check ((Kept $p) -eq 'v2.1 v2.0 v1.2 v0.3.1') "2.1 latest, 2.0 before it, 1.2 final of 1.x: $(Kept $p)"

# a candidate for the next release stays; one older than the newest final goes
$p = Get-HvKeepPlan @((Rel 'v1.1.0-rc.2' -Pre), (Rel 'v1.0.1' -Latest), (Rel 'v1.0.1-rc.3' -Pre), (Rel 'v1.0'))
Check ((Kept $p) -eq 'v1.1.0-rc.2 v1.0.1 v1.0') "rc kept only while newer; 1.0 is the one before: $(Kept $p)"
$p = Get-HvKeepPlan @((Rel 'v1.1.0-rc.2' -Pre), (Rel 'v1.0.1' -Latest), (Rel 'v1.0.1-rc.3' -Pre), (Rel 'v1.0')) $true
Check ((Gone $p) -eq 'v1.0.1-rc.3 v1.0') "an old rc and the previous go after the clean week: $(Gone $p)"

# never: the models release, a draft, a tag the rule cannot read, the Latest
$p = Get-HvKeepPlan @((Rel 'v1.0.2'), (Rel 'v1.0.1' -Latest), (Rel 'v1.0'), (Rel 'v1.1-beta' -Draft), (Rel 'special'), (Rel 'models'))
Check ((Kept $p) -match 'v1\.0\.1' -and (Kept $p) -match 'v1\.1-beta' -and (Kept $p) -match 'special' -and (Kept $p) -match 'models') "safe ones kept: $(Kept $p)"
Check (($p | Where-Object Tag -eq 'models').Why -match 'models') 'models says why'
Check ((Gone $p) -eq '') "nothing goes: 1.0.2 is newer than Latest, 1.0.1 is Latest, 1.0 is the one before: $(Gone $p)"
$p = Get-HvKeepPlan @((Rel 'v1.0.2'), (Rel 'v1.0.1' -Latest), (Rel 'v1.0')) $true
Check ((Gone $p) -eq 'v1.0') "only v1.0 goes after the clean week: $(Gone $p)"

# the plan only lists: no command deletes anything here
Check ((Get-Content (Join-Path $PSScriptRoot 'release-keep.ps1') -Raw) -notmatch 'gh release delete|Remove-Item') 'the keep rule file deletes nothing'

# the dry run's list is exactly the releases that would go
Check (((Format-HvDeleteList $p) -join ',') -eq 'delete v1.0') 'delete list'
Check ((Format-HvDeleteList (Get-HvKeepPlan $today)).Count -eq 0) 'empty delete list'

Write-Host "ok: $script:n checks"
