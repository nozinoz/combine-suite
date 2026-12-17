<#
.SYNOPSIS
    Strictly read-only audit checklist for stale release ZIPs, merged crate-q* branches,
    and legacy worktree/hold folders.
.DESCRIPTION
    Reports cleanup candidates without modifying or deleting any files, folders, or git branches.
    Supports -DryRun for explicit checklist preview mode.
#>
param(
    [switch]$DryRun,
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

Write-Host "============================================================"
Write-Host ("Combine Suite Legacy Cleanup Audit {0}" -f ($(if ($DryRun) { "[DRY-RUN]" } else { "[READ-ONLY]" })))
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
if ($allZips.Count -eq 0) {
    Write-Host "  No ZIP artifacts found."
} else {
    $groups = $allZips | Group-Object -Property Root, Component
    foreach ($grp in $groups) {
        $sorted = $grp.Group | Sort-Object -Property LastWriteTime -Descending
        $idx = 0
        foreach ($item in $sorted) {
            $idx++
            $status = if ($idx -le $KeepLatest) { "KEEP " } else { "STALE" }
            if ($status -eq "STALE") {
                $staleZipCount++
                $staleZipBytes += $item.Length
            }
            Write-Host ("  [{0}] {1,-10} {2}  ({3})" -f $status, (Format-ByteSize $item.Length), $item.FullName, $item.LastWriteTime.ToString("yyyy-MM-dd HH:mm"))
        }
    }
}
Write-Host ("  Summary: {0} total ZIP(s), {1} stale candidate(s) ({2})" -f $allZips.Count, $staleZipCount, (Format-ByteSize $staleZipBytes))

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
Write-Host ("Mode: READ-ONLY AUDIT{0} - 0 items deleted or modified." -f ($(if ($DryRun) { " (-DryRun)" } else { "" })))
Write-Host ("Stale ZIPs: {0} ({1}) | Merged crate-q*: {2} | Legacy wt-q*: {3} ({4}) | Hold lib-*: {5} ({6})" -f $staleZipCount, (Format-ByteSize $staleZipBytes), $mergedCrateQ.Count, $wtCount, (Format-ByteSize $wtBytes), $holdCount, (Format-ByteSize $holdBytes))
Write-Host "------------------------------------------------------------"
exit 0
