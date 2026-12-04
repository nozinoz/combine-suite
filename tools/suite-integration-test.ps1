<#
.SYNOPSIS
    Scratch-only cross-app integration test for Combine Suite (Package Manager, DECKS, Console).
#>
param(
    [string]$DecksExe = "apps/decks/app/target/release/decks.exe",
    [string]$ConsoleExe = "target/release/console.exe",
    [string]$PkgMgrExe = "target/release/combine-package-manager.exe"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($DecksExe)) { $DecksExe = Join-Path $RepoRoot $DecksExe }
if (-not [System.IO.Path]::IsPathRooted($ConsoleExe)) { $ConsoleExe = Join-Path $RepoRoot $ConsoleExe }
if (-not [System.IO.Path]::IsPathRooted($PkgMgrExe)) { $PkgMgrExe = Join-Path $RepoRoot $PkgMgrExe }

foreach ($req in @($DecksExe, $ConsoleExe, $PkgMgrExe)) {
    if (-not (Test-Path $req)) {
        throw "Required binary not found: $req"
    }
}

$winlibs = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter 'BrechtSanders.WinLibs*' -ErrorAction SilentlyContinue |
    Select-Object -First 1
if ($winlibs) {
    $mingwBin = Join-Path $winlibs.FullName 'mingw64\bin'
    if (Test-Path $mingwBin) {
        $env:PATH = "$mingwBin;$env:PATH"
    }
}

function Invoke-CheckedExe {
    param(
        [string]$ExePath,
        [string]$Arguments,
        [hashtable]$EnvVars = @{},
        [int]$TimeoutMs = 30000
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $ExePath
    $psi.WorkingDirectory = Split-Path -Parent $ExePath
    $psi.Arguments = $Arguments
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    foreach ($k in $EnvVars.Keys) {
        $psi.EnvironmentVariables[$k] = $EnvVars[$k]
    }
    $proc = [System.Diagnostics.Process]::Start($psi)
    $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
    $stderrTask = $proc.StandardError.ReadToEndAsync()
    if (-not $proc.WaitForExit($TimeoutMs)) {
        $proc.Kill()
        throw "$ExePath $Arguments timed out after ${TimeoutMs}ms"
    }
    $stdout = $stdoutTask.GetAwaiter().GetResult().Trim()
    $stderr = $stderrTask.GetAwaiter().GetResult().Trim()
    if ($proc.ExitCode -ne 0) {
        throw "$ExePath $Arguments failed (exit $($proc.ExitCode)): $stderr $stdout"
    }
    return $stdout
}

$scratch = Join-Path $env:TEMP ("combine-suite-int-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Path $scratch -Force | Out-Null

try {
    # 1. Scratch Crate library.db seed (UTF-8 empty placeholder or valid SQLite scratch)
    $dbPath = Join-Path $scratch "library.db"
    [System.IO.File]::WriteAllBytes($dbPath, [byte[]]@())

    # 2. Verify DECKS --build-info & telemetry emission
    $telemetryPath = Join-Path $scratch "console-telemetry.json"
    $bi = Invoke-CheckedExe -ExePath $DecksExe -Arguments "--build-info"
    Write-Host "DECKS build-info: $bi"

    $decksShot = Join-Path $scratch "decks.png"
    Invoke-CheckedExe -ExePath $DecksExe -Arguments "--screenshot `"$decksShot`"" -EnvVars @{
        "COMBINE_CRATE_DB_PATH"  = $dbPath
        "COMBINE_TELEMETRY_PATH" = $telemetryPath
    } | Out-Null

    if (-not (Test-Path $telemetryPath)) {
        throw "Expected console-telemetry.json was not written to $telemetryPath"
    }
    $t = Get-Content $telemetryPath -Raw | ConvertFrom-Json
    if ($null -eq $t.api_version -or $null -eq $t.master_bpm -or $null -eq $t.overload -or $null -eq $t.decks) {
        throw "console-telemetry.json missing required fields"
    }
    Write-Host "DECKS telemetry JSON validated ($telemetryPath)."

    # 3. Verify Console --screenshot reading live telemetry AND --demo
    $cLive = Join-Path $scratch "console-live.png"
    Invoke-CheckedExe -ExePath $ConsoleExe -Arguments "--screenshot `"$cLive`"" -EnvVars @{
        "COMBINE_TELEMETRY_PATH" = $telemetryPath
    } | Out-Null
    if (-not (Test-Path $cLive) -or (Get-Item $cLive).Length -le 10240) {
        throw "console.exe --screenshot (live telemetry) PNG missing or <= 10 KB"
    }
    Write-Host "Console live-telemetry screenshot validated ($((Get-Item $cLive).Length) bytes)."

    $cDemo = Join-Path $scratch "console-demo.png"
    Invoke-CheckedExe -ExePath $ConsoleExe -Arguments "--screenshot `"$cDemo`" --demo" | Out-Null
    if (-not (Test-Path $cDemo) -or (Get-Item $cDemo).Length -le 10240) {
        throw "console.exe --screenshot --demo PNG missing or <= 10 KB"
    }
    Write-Host "Console demo screenshot validated ($((Get-Item $cDemo).Length) bytes)."

    # 4. Package Manager Ed25519 keygen -> sign -> verify round-trip (UTF-8 without BOM)
    $keyPrefix = Join-Path $scratch "relkey"
    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--keygen `"$keyPrefix`"" | Out-Null

    $mPath = Join-Path $scratch "manifest.json"
    [System.IO.File]::WriteAllText($mPath, '{"schema_version":1,"components":[]}', (New-Object System.Text.UTF8Encoding($false)))

    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--sign-manifest `"$mPath`" --key `"$keyPrefix.key`"" | Out-Null
    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--verify-manifest `"$mPath`" --pubkey `"$keyPrefix.pub`"" | Out-Null
    Write-Host "Package Manager Ed25519 round-trip validated."
}
finally {
    Remove-Item -Recurse -Force $scratch -ErrorAction SilentlyContinue
}
