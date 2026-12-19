<#
.SYNOPSIS
    Stages Combine Suite binaries and builds unified MSI (WiX) or EXE (Inno Setup) installers.
.DESCRIPTION
    Collects built suite binaries from target/release (and apps/decks/app/target/release),
    generates SHA-256 checksums, optionally signs a staged manifest, and builds either
    a WiX v4 MSI (`combine-suite.wxs`) or Inno Setup installer (`combine-suite.iss`).
    Supports `-DryRun` and `-Tool stage-only` so validation works cleanly without WiX/Inno installed.
#>
param(
    [ValidateSet("auto", "wix", "inno", "stage-only")]
    [string]$Tool = "auto",
    [string]$Version = "0.5.5",
    [string]$RepoRoot = (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))),
    [string]$StageDir = (Join-Path $PSScriptRoot "stage"),
    [string]$OutDir = (Join-Path $PSScriptRoot "dist"),
    [string]$SignKey = $env:COMBINE_SIGNING_KEY,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"

$components = @(
    @{ Slug = "package-manager"; Exe = "combine-package-manager.exe"; RelDir = "target\release" },
    @{ Slug = "decks"; Exe = "decks.exe"; RelDir = "apps\decks\app\target\release" },
    @{ Slug = "crate"; Exe = "crate.exe"; RelDir = "target\release" },
    @{ Slug = "console"; Exe = "console.exe"; RelDir = "target\release" },
    @{ Slug = "link"; Exe = "combine-link.exe"; RelDir = "target\release" },
    @{ Slug = "assist"; Exe = "combine-assist.exe"; RelDir = "target\release" },
    @{ Slug = "synth"; Exe = "synth.exe"; RelDir = "target\release" },
    @{ Slug = "trellis"; Exe = "trellis.exe"; RelDir = "target\release" },
    @{ Slug = "kit"; Exe = "combine-kit.exe"; RelDir = "target\release" }
)

Write-Host "============================================================"
Write-Host "Combine Suite Unified Installer Builder (v$Version)"
Write-Host "RepoRoot: $RepoRoot"
Write-Host "Tool:     $Tool | DryRun: $DryRun"
Write-Host "============================================================"

$foundCount = 0
$checksumLines = [System.Collections.Generic.List[string]]::new()

if (-not $DryRun) {
    if (Test-Path $StageDir) { Remove-Item -LiteralPath $StageDir -Recurse -Force }
    New-Item -ItemType Directory -Path (Join-Path $StageDir "bin") -Force | Out-Null
    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
}

foreach ($c in $components) {
    $srcPath = Join-Path (Join-Path $RepoRoot $c.RelDir) $c.Exe
    if (-not (Test-Path $srcPath)) {
        $altPath = Join-Path (Join-Path $RepoRoot "target\release") $c.Exe
        if (Test-Path $altPath) { $srcPath = $altPath }
    }
    $exists = Test-Path $srcPath
    if ($exists) {
        $foundCount++
        $sha = (Get-FileHash $srcPath -Algorithm SHA256).Hash.ToLowerInvariant()
        $checksumLines.Add("$sha  bin/$($c.Slug)/$($c.Exe)")
        Write-Host ("  [FOUND ] {0,-16} -> {1} ({2})" -f $c.Slug, $srcPath, $sha.Substring(0, 12))
        if (-not $DryRun) {
            $dstDir = Join-Path (Join-Path $StageDir "bin") $c.Slug
            New-Item -ItemType Directory -Path $dstDir -Force | Out-Null
            Copy-Item -LiteralPath $srcPath -Destination (Join-Path $dstDir $c.Exe) -Force
            $wv2 = Join-Path (Split-Path -Parent $srcPath) "WebView2Loader.dll"
            if (Test-Path $wv2) {
                Copy-Item -LiteralPath $wv2 -Destination (Join-Path $dstDir "WebView2Loader.dll") -Force
            }
        }
    } else {
        Write-Host ("  [MISS  ] {0,-16} (expected at {1})" -f $c.Slug, $srcPath)
    }
}

if (-not $DryRun -and $checksumLines.Count -gt 0) {
    Set-Content -Path (Join-Path $StageDir "SHA256SUMS.txt") -Value $checksumLines -Encoding UTF8
}

$wixCmd = Get-Command "wix" -ErrorAction SilentlyContinue
$isccCmd = Get-Command "iscc" -ErrorAction SilentlyContinue
if (-not $isccCmd -and (Test-Path "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe")) {
    $isccCmd = Get-Item "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
}

$selectedTool = $Tool
if ($selectedTool -eq "auto") {
    if ($wixCmd) { $selectedTool = "wix" }
    elseif ($isccCmd) { $selectedTool = "inno" }
    else { $selectedTool = "stage-only" }
}

Write-Host ""
Write-Host ("Staged/Checked: {0}/{1} binaries | Selected packager: {2}" -f $foundCount, $components.Count, $selectedTool)

if ($DryRun) {
    $wxs = Join-Path $PSScriptRoot "combine-suite.wxs"
    $iss = Join-Path $PSScriptRoot "combine-suite.iss"
    if (-not (Test-Path $wxs)) { throw "Missing WiX recipe: $wxs" }
    if (-not (Test-Path $iss)) { throw "Missing Inno recipe: $iss" }
    [xml]$null = Get-Content $wxs -Raw
    Write-Host "[DRY-RUN] Verified XML syntax of combine-suite.wxs and presence of combine-suite.iss."
    exit 0
}

if ($selectedTool -eq "wix") {
    if (-not $wixCmd) { throw "WiX v4 ('wix') not found on PATH." }
    if ($foundCount -lt $components.Count) {
        throw "WiX unified MSI requires all $($components.Count) staged binaries (found $foundCount)."
    }
    $msiOut = Join-Path $OutDir "Combine-Suite-v$Version-x64.msi"
    & $wixCmd.Source build (Join-Path $PSScriptRoot "combine-suite.wxs") `
        -d "SuiteVersion=$Version" `
        -d "StageDir=$StageDir" `
        -o $msiOut
    if ($LASTEXITCODE -ne 0) { throw "WiX build failed with exit $LASTEXITCODE" }
    Write-Host "Built MSI installer: $msiOut"
} elseif ($selectedTool -eq "inno") {
    if (-not $isccCmd) { throw "Inno Setup ('iscc') not found on PATH." }
    $isccExe = if ($isccCmd.PSObject.Properties['Source']) { $isccCmd.Source } else { $isccCmd.FullName }
    & $isccExe "/DSuiteVersion=$Version" "/DStageDir=$StageDir" "/DOutputDir=$OutDir" (Join-Path $PSScriptRoot "combine-suite.iss")
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup build failed with exit $LASTEXITCODE" }
    Write-Host "Built Inno Setup installer under: $OutDir"
} else {
    Write-Host "Stage-only complete (WiX/Inno not invoked). Checksums written to $StageDir\SHA256SUMS.txt"
}
exit 0
