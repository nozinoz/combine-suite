<#
.SYNOPSIS
    Audit checklist and optional opt-in stale release ZIP / merged swarm branch cleaner for Combine Suite.
.DESCRIPTION
    By default (and with -DryRun), strictly read-only: reports stale release ZIPs,
    merged crate-q* branches, swarm-* branches, stale lockfiles, and legacy worktree/hold folders
    without deleting anything.
    When -PruneZips is passed (without -DryRun), deletes ONLY superseded [STALE] release
    ZIPs in target/release and apps/decks/runs/ while preserving at least KeepLatest
    highest-SemVer archives per component.
    When -CleanMergedSwarmBranches is passed (without -DryRun), runs safe `git branch -d`
    ONLY on local `swarm-*` branches already merged into HEAD and not attached to any active worktree.
    Never deletes dev1-hold, legacy folders, or remote GitHub releases.
#>
param(
    [switch]$DryRun,
    [switch]$PruneZips,
    [switch]$CleanMergedSwarmBranches,
    [int]$KeepLatest = 1,
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$LegacyWtRoot = "C:\Claude\Combine\code",
    [string]$DevHoldRoot = "C:\HvCapture\dev1-hold"
)

$ErrorActionPreference = "Stop"
if ($KeepLatest -lt 1) { $KeepLatest = 1 }

function Format-ByteSize([long]$Bytes) {
    if ($Bytes -ge 1GB) { return "{0:N2} GB" -f ($Bytes / 1GB) }
    if ($Bytes -ge 1MB) { return "{0:N2} MB" -f ($Bytes / 1MB) }
    if ($Bytes -ge 1KB) { return "{0:N1} KB" -f ($Bytes / 1KB) }
    return "$Bytes B"
}

function Get-ZipComponentKey([string]$FileName) {
    if ($FileName -match '^([a-zA-Z0-9_-]+?)-v\d') {
        return $Matches[1].ToLowerInvariant()
    }
    return "__other__"
}

function Get-ZipSemVer([string]$FileName) {
    if ($FileName -match '-v(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?') {
        $maj = [int]$Matches[1]
        $min = [int]$Matches[2]
        $pat = [int]$Matches[3]
        $rev = if ($Matches[4]) { [int]$Matches[4] } else { 0 }
        return [version]::new($maj, $min, $pat, $rev)
    }
    if ($FileName -match '-v(\d+)\.(\d+)') {
        return [version]::new([int]$Matches[1], [int]$Matches[2], 0, 0)
    }
    return [version]::new(0, 0, 0, 0)
}

function Get-FolderSizeBytes([string]$FolderPath) {
    try {
        $sum = (Get-ChildItem -Path $FolderPath -Recurse -File -Force -ErrorAction SilentlyContinue |
            Measure-Object -Property Length -Sum).Sum
        if ($null -eq $sum) { return [long]0 }
        return [long]$sum
    } catch {
        return [long]0
    }
}

$modeParts = @()
if ($DryRun) { $modeParts += "DRY-RUN" }
if ($PruneZips) { $modeParts += "PRUNE-ZIPS" }
if ($CleanMergedSwarmBranches) { $modeParts += "CLEAN-MERGED-SWARM" }
$modeLabel = if ($modeParts.Count -gt 0) { "[" + ($modeParts -join " + ") + "]" } else { "[READ-ONLY]" }
Write-Host "============================================================"
Write-Host ("Combine Suite Legacy Cleanup Audit {0}" -f $modeLabel)
Write-Host "RepoRoot: $RepoRoot"
Write-Host "KeepLatest per component: $KeepLatest"
Write-Host "============================================================"

# 1. Stale ZIP artifacts in target/release & apps/decks/runs/
Write-Host ""
Write-Host "[1] ZIP Artifacts Audit (target/release & apps/decks/runs/)"
$zipRoots = @(
    (Join-Path $RepoRoot "target\release"),
    (Join-Path $RepoRoot "apps\decks\runs")
)

$allZips = @()
foreach ($zr in $zipRoots) {
    if (Test-Path $zr) {
        $found = Get-ChildItem -Path $zr -Filter "*.zip" -Recurse -File -ErrorAction SilentlyContinue
        foreach ($f in $found) {
            $allZips += [PSCustomObject]@{
                Root          = $zr
                Component     = Get-ZipComponentKey $f.Name
                SemVer        = Get-ZipSemVer $f.Name
                Name          = $f.Name
                FullName      = $f.FullName
                Length        = [long]$f.Length
                LastWriteTime = $f.LastWriteTime
            }
        }
    } else {
        Write-Host "  (missing directory: $zr)"
    }
}

$staleZipCount = 0
[long]$staleZipBytes = 0
$prunedZipCount = 0
[long]$prunedZipBytes = 0
$staleZipTargets = [System.Collections.Generic.List[object]]::new()

if ($allZips.Count -eq 0) {
    Write-Host "  No ZIP artifacts found."
} else {
    $groups = $allZips | Group-Object -Property Component
    foreach ($grp in $groups) {
        $sorted = $grp.Group | Sort-Object -Property @{ Expression = { $_.SemVer }; Descending = $true }, @{ Expression = { $_.LastWriteTime }; Descending = $true }
        $keepItems = @()
        $staleItems = @()
        $idx = 0
        foreach ($item in $sorted) {
            $idx++
            $isUntagged = ($item.Component -eq "__other__")
            $status = if ($isUntagged -or $idx -le $KeepLatest) { "KEEP " } else { "STALE" }
            if ($status -eq "KEEP ") {
                $keepItems += $item
            } else {
                $staleItems += $item
                $staleZipCount++
                $staleZipBytes += $item.Length
            }
            Write-Host ("  [{0}] {1,-10} {2}  ({3})" -f $status, (Format-ByteSize $item.Length), $item.FullName, $item.LastWriteTime.ToString("yyyy-MM-dd HH:mm"))
        }
        # Only queue stale items for prune if at least KeepLatest valid KEEP archive(s) exist on disk for this component
        if ($grp.Name -ne "__other__" -and $keepItems.Count -ge $KeepLatest) {
            $allKeepExist = $true
            foreach ($k in $keepItems) {
                if (-not (Test-Path $k.FullName)) { $allKeepExist = $false; break }
            }
            if ($allKeepExist) {
                foreach ($s in $staleItems) { $staleZipTargets.Add($s) }
            }
        }
    }
}
Write-Host ("  Summary: {0} total ZIP(s), {1} stale candidate(s) ({2})" -f $allZips.Count, $staleZipCount, (Format-ByteSize $staleZipBytes))

if ($PruneZips -and -not $DryRun) {
    Write-Host ""
    Write-Host "[1b] Pruning Superseded Stale ZIPs (KeepLatest=$KeepLatest preserved)"
    foreach ($item in $staleZipTargets) {
        if (Test-Path $item.FullName) {
            Remove-Item -LiteralPath $item.FullName -Force
            $prunedZipCount++
            $prunedZipBytes += $item.Length
            Write-Host ("  [PRUNED] {0,-10} {1}" -f (Format-ByteSize $item.Length), $item.FullName)
        }
    }
    Write-Host ("  Pruned: {0} ZIP(s) ({1})" -f $prunedZipCount, (Format-ByteSize $prunedZipBytes))
} elseif ($PruneZips -and $DryRun) {
    Write-Host ("  [DRY-RUN] Would prune {0} stale ZIP(s) ({1}); 0 items deleted." -f $staleZipTargets.Count, (Format-ByteSize $staleZipBytes))
}

# 2. Merged crate-q* branches
Write-Host ""
Write-Host "[2] Git Branches Audit (crate-q*)"
$mergedCrateQ = @()
$unmergedCrateQ = @()
if (Test-Path $RepoRoot) {
    $mergedRaw = & git -C $RepoRoot branch --merged HEAD --list "crate-q*" 2>$null
    foreach ($line in $mergedRaw) {
        $name = $line.Trim().TrimStart('*').Trim()
        if ($name) { $mergedCrateQ += $name }
    }
    $allRaw = & git -C $RepoRoot branch --list "crate-q*" 2>$null
    foreach ($line in $allRaw) {
        $name = $line.Trim().TrimStart('*').Trim()
        if ($name -and ($mergedCrateQ -notcontains $name)) {
            $unmergedCrateQ += $name
        }
    }
}

if ($mergedCrateQ.Count -eq 0 -and $unmergedCrateQ.Count -eq 0) {
    Write-Host "  No local crate-q* branches found."
} else {
    foreach ($b in $mergedCrateQ) {
        Write-Host "  [MERGED  ] $b  (candidate for manual 'git branch -d')"
    }
    foreach ($b in $unmergedCrateQ) {
        Write-Host "  [UNMERGED] $b  (keep until reviewed)"
    }
}

# 2b. Swarm branches & stale lockfiles inventory + optional non-destructive merged branch cleanup
Write-Host ""
Write-Host "[2b] Swarm Branches & Lockfiles Audit (swarm-*)"
$activeWorktreeBranches = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
$mergedSwarm = @()
$unmergedSwarm = @()
$cleanedSwarmCount = 0
$staleLockfiles = @()

if (Test-Path $RepoRoot) {
    $wtLines = & git -C $RepoRoot worktree list --porcelain 2>$null
    foreach ($line in $wtLines) {
        if ($line -match '^branch\s+refs/heads/(.+)$') {
            [void]$activeWorktreeBranches.Add($Matches[1].Trim())
        }
    }

    $mergedSwarmRaw = & git -C $RepoRoot branch --merged HEAD --list "swarm-*" 2>$null
    foreach ($line in $mergedSwarmRaw) {
        $name = $line.Trim().TrimStart('*', '+').Trim()
        if ($name) { $mergedSwarm += $name }
    }
    $allSwarmRaw = & git -C $RepoRoot branch --list "swarm-*" 2>$null
    foreach ($line in $allSwarmRaw) {
        $name = $line.Trim().TrimStart('*', '+').Trim()
        if ($name -and ($mergedSwarm -notcontains $name)) {
            $unmergedSwarm += $name
        }
    }

    $gitDir = & git -C $RepoRoot rev-parse --git-dir 2>$null
    if ($gitDir) {
        $resolvedGitDir = if ([System.IO.Path]::IsPathRooted($gitDir)) { $gitDir } else { Join-Path $RepoRoot $gitDir }
        if (Test-Path $resolvedGitDir) {
            $staleLockfiles += Get-ChildItem -Path $resolvedGitDir -Filter "*.lock" -File -ErrorAction SilentlyContinue
        }
    }
    $staleLockfiles += Get-ChildItem -Path $RepoRoot -Depth 2 -Filter "*.lock.tmp" -File -ErrorAction SilentlyContinue
}

if ($mergedSwarm.Count -eq 0 -and $unmergedSwarm.Count -eq 0) {
    Write-Host "  No local swarm-* branches found."
} else {
    foreach ($b in $mergedSwarm) {
        $inUse = $activeWorktreeBranches.Contains($b)
        $tag = if ($inUse) { "MERGED+WT" } else { "MERGED   " }
        $note = if ($inUse) { "(attached to active worktree — keep)" } else { "(safe candidate for 'git branch -d')" }
        Write-Host "  [$tag] $b  $note"
    }
    foreach ($b in $unmergedSwarm) {
        Write-Host "  [UNMERGED ] $b  (keep — unmerged work)"
    }
}

if ($staleLockfiles.Count -eq 0) {
    Write-Host "  No stale git/build lockfiles found."
} else {
    foreach ($lf in $staleLockfiles) {
        Write-Host ("  [LOCKFILE ] {0}  ({1})" -f $lf.FullName, $lf.LastWriteTime.ToString("yyyy-MM-dd HH:mm"))
    }
}

$cleanCandidates = @($mergedSwarm | Where-Object { -not $activeWorktreeBranches.Contains($_) })
if ($CleanMergedSwarmBranches -and -not $DryRun) {
    Write-Host ""
    Write-Host "[2c] Cleaning Merged Detached Swarm Branches (safe 'git branch -d' only)"
    foreach ($b in $cleanCandidates) {
        & git -C $RepoRoot branch -d $b 2>$null
        if ($LASTEXITCODE -eq 0) {
            $cleanedSwarmCount++
            Write-Host "  [DELETED  ] $b"
        } else {
            Write-Host "  [SKIPPED  ] $b (git branch -d refused)"
        }
    }
} elseif ($CleanMergedSwarmBranches -and $DryRun) {
    Write-Host ("  [DRY-RUN] Would safely delete {0} merged detached swarm-* branch(es); 0 branches deleted." -f $cleanCandidates.Count)
}

# 3. Inventory of legacy C:\Claude\Combine\code\wt-q*
Write-Host ""
Write-Host "[3] Legacy Worktree Inventory ($LegacyWtRoot\wt-q*)"
[long]$wtBytes = 0
$wtCount = 0
if (Test-Path $LegacyWtRoot) {
    $wtDirs = Get-ChildItem -Path $LegacyWtRoot -Directory -Filter "wt-q*" -ErrorAction SilentlyContinue | Sort-Object Name
    if ($wtDirs.Count -eq 0) {
        Write-Host "  No wt-q* folders found."
    } else {
        foreach ($d in $wtDirs) {
            $sz = Get-FolderSizeBytes $d.FullName
            $wtBytes += $sz
            $wtCount++
            Write-Host ("  [INVENTORY] {0,-10} {1}  ({2})" -f (Format-ByteSize $sz), $d.FullName, $d.LastWriteTime.ToString("yyyy-MM-dd HH:mm"))
        }
    }
} else {
    Write-Host "  (parent path not present on host: $LegacyWtRoot)"
}

# 4. Inventory of legacy C:\HvCapture\dev1-hold\lib-*
Write-Host ""
Write-Host "[4] Legacy Dev1-Hold Library Inventory ($DevHoldRoot\lib-*)"
[long]$holdBytes = 0
$holdCount = 0
if (Test-Path $DevHoldRoot) {
    $holdDirs = Get-ChildItem -Path $DevHoldRoot -Directory -Filter "lib-*" -ErrorAction SilentlyContinue | Sort-Object Name
    if ($holdDirs.Count -eq 0) {
        Write-Host "  No lib-* folders found."
    } else {
        foreach ($d in $holdDirs) {
            $sz = Get-FolderSizeBytes $d.FullName
            $holdBytes += $sz
            $holdCount++
            Write-Host ("  [INVENTORY] {0,-10} {1}  ({2})" -f (Format-ByteSize $sz), $d.FullName, $d.LastWriteTime.ToString("yyyy-MM-dd HH:mm"))
        }
    }
} else {
    Write-Host "  (parent path not present on host: $DevHoldRoot)"
}

Write-Host ""
Write-Host "------------------------------------------------------------"
if (($PruneZips -or $CleanMergedSwarmBranches) -and -not $DryRun) {
    Write-Host ("Mode: CLEANUP - {0} stale ZIP(s) deleted ({1}), {2} merged swarm branch(es) deleted; dev1-hold, legacy folders, unmerged branches, and remote releases untouched." -f $prunedZipCount, (Format-ByteSize $prunedZipBytes), $cleanedSwarmCount)
} else {
    Write-Host ("Mode: READ-ONLY AUDIT{0} - 0 items deleted or modified." -f ($(if ($DryRun) { " (-DryRun)" } else { "" })))
}
Write-Host ("Stale ZIPs: {0} ({1}) | Pruned ZIPs: {2} ({3}) | Merged crate-q*: {4} | Merged swarm-*: {5} (Deleted: {6}) | Lockfiles: {7} | Legacy wt-q*: {8} ({9}) | Hold lib-*: {10} ({11})" -f $staleZipCount, (Format-ByteSize $staleZipBytes), $prunedZipCount, (Format-ByteSize $prunedZipBytes), $mergedCrateQ.Count, $mergedSwarm.Count, $cleanedSwarmCount, $staleLockfiles.Count, $wtCount, (Format-ByteSize $wtBytes), $holdCount, (Format-ByteSize $holdBytes))
Write-Host "------------------------------------------------------------"
exit 0
