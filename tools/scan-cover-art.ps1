<#
.SYNOPSIS
  Read-only scanner for record sleeve (cover) art and record centre (label) art.
  Never modifies audio files or _Serato_ folders; writes only to the cache directory.
#>
param(
    [string]$MusicRoot = "C:\Music",
    [string]$CacheDir = "$env:LOCALAPPDATA\Combine\Crate\art-cache"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $CacheDir | Out-Null

$sleeveNames = @("cover", "folder", "front", "sleeve", "album")
$labelNames  = @("label", "centre", "center", "disc", "vinyl")
$exts        = @(".jpg", ".jpeg", ".png", ".webp")

function Find-ArtFile {
    param([string]$Dir, [string[]]$Names)
    foreach ($n in $Names) {
        foreach ($e in $exts) {
            $p = Join-Path $Dir "$n$e"
            if (Test-Path $p) { return $p }
        }
    }
    return $null
}

if (-not (Test-Path $MusicRoot)) {
    Write-Host "MusicRoot not found: $MusicRoot"
    exit 0
}

$folders = Get-ChildItem -Path $MusicRoot -Directory -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -notmatch '_Serato_' }

$sleeveCount = 0
$labelCount  = 0

foreach ($dir in @($MusicRoot) + $folders.FullName) {
    $hasAudio = Get-ChildItem -Path $dir -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Extension -match '^\.(mp3|flac|wav|aiff|m4a|ogg)$' } |
        Select-Object -First 1
    if (-not $hasAudio) { continue }

    $key = [BitConverter]::ToString(
        [System.Security.Cryptography.SHA256]::Create().ComputeHash(
            [System.Text.Encoding]::UTF8.GetBytes($dir.ToLowerInvariant())
        )
    ).Replace("-", "").Substring(0, 16)

    $outDir = Join-Path $CacheDir $key
    $sleeve = Find-ArtFile -Dir $dir -Names $sleeveNames
    $label  = Find-ArtFile -Dir $dir -Names $labelNames

    if ($sleeve -or $label) {
        New-Item -ItemType Directory -Force -Path $outDir | Out-Null
        if ($sleeve) {
            Copy-Item $sleeve (Join-Path $outDir ("sleeve" + [IO.Path]::GetExtension($sleeve))) -Force
            $sleeveCount++
        }
        if ($label) {
            Copy-Item $label (Join-Path $outDir ("label" + [IO.Path]::GetExtension($label))) -Force
            $labelCount++
        }
    }
}

Write-Host "Scan complete (read-only): cached $sleeveCount sleeve(s) and $labelCount centre label(s) into $CacheDir"
