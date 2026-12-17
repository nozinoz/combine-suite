<#
.SYNOPSIS
    Scratch-only cross-app integration test for Combine Suite
    (DECKS, Console, Combine Link, EngineService IPC/TCP, and Package Manager).
#>
param(
    [string]$DecksExe = "apps/decks/app/target/release/decks.exe",
    [string]$ConsoleExe = "target/release/console.exe",
    [string]$PkgMgrExe = "target/release/combine-package-manager.exe",
    [string]$LinkExe = "target/release/combine-link.exe",
    [switch]$SkipCargoProbes,
    [string]$CargoManifestRoot = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($CargoManifestRoot)) {
    $CargoManifestRoot = $RepoRoot
}
if (-not [System.IO.Path]::IsPathRooted($DecksExe)) { $DecksExe = Join-Path $RepoRoot $DecksExe }
if (-not [System.IO.Path]::IsPathRooted($ConsoleExe)) { $ConsoleExe = Join-Path $RepoRoot $ConsoleExe }
if (-not [System.IO.Path]::IsPathRooted($PkgMgrExe)) { $PkgMgrExe = Join-Path $RepoRoot $PkgMgrExe }
if (-not [System.IO.Path]::IsPathRooted($LinkExe)) { $LinkExe = Join-Path $RepoRoot $LinkExe }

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
if (-not $env:CPAL_ASIO_DIR -and (Test-Path "C:\SDK\ASIOSDK")) { $env:CPAL_ASIO_DIR = "C:\SDK\ASIOSDK" }
if (-not $env:ASIO_SYS_BINDINGS -and (Test-Path "C:\SDK\asio_bindings.rs")) { $env:ASIO_SYS_BINDINGS = "C:\SDK\asio_bindings.rs" }

function Invoke-CheckedExe {
    param(
        [string]$ExePath,
        [string]$Arguments,
        [hashtable]$EnvVars = @{},
        [int]$TimeoutMs = 30000,
        [switch]$ExpectFailure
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
    if ($ExpectFailure) {
        if ($proc.ExitCode -eq 0) {
            throw "$ExePath $Arguments unexpectedly succeeded (expected non-zero exit)"
        }
    } elseif ($proc.ExitCode -ne 0) {
        throw "$ExePath $Arguments failed (exit $($proc.ExitCode)): $stderr $stdout"
    }
    return $stdout
}

function Invoke-BuildSlotCargo {
    param(
        [string]$Label,
        [string]$CargoCmd
    )
    $slotScript = "C:\HvCapture\tools\with-build-slot.ps1"
    if (-not (Test-Path $slotScript)) {
        throw "Mandatory build-slot wrapper not found: $slotScript"
    }
    Push-Location $CargoManifestRoot
    $prevPref = $ErrorActionPreference
    try {
        $ErrorActionPreference = "Continue"
        & powershell -NoProfile -File $slotScript -Label $Label -Run $CargoCmd
        if ($LASTEXITCODE -ne 0) {
            throw "Cargo probe [$Label] failed with exit code $LASTEXITCODE"
        }
    } finally {
        $ErrorActionPreference = $prevPref
        Pop-Location
    }
}

$scratch = Join-Path $env:TEMP ("combine-suite-int-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Path $scratch -Force | Out-Null

try {
    # 1. Scratch Crate library.db seed (never touch C:\CrateLibrary)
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

    # 4. Package Manager Ed25519 keygen -> 9-component manifest sign -> verify + tamper/wrong-key rejection
    $keyPrefix = Join-Path $scratch "relkey"
    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--keygen `"$keyPrefix`"" | Out-Null
    $keyPrefix2 = Join-Path $scratch "relkey2"
    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--keygen `"$keyPrefix2`"" | Out-Null

    $mPath = Join-Path $scratch "manifest.json"
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    $nineSlugs = @("decks", "crate", "console", "link", "package-manager", "trellis", "kit", "assist", "synth")
    $compEntries = $nineSlugs | ForEach-Object {
        @{
            id              = $_
            version         = @{ major = 0; minor = 0; patch = 1 }
            min_api_version = 1
            sha256          = ("a" * 64)
            download_url    = "https://example.invalid/$_-v0.0.1-win64.zip"
        }
    }
    $manifestObj = [pscustomobject]@{
        schema_version = 1
        components     = $compEntries
    }
    $manifestJson = $manifestObj | ConvertTo-Json -Depth 5
    [System.IO.File]::WriteAllText($mPath, $manifestJson, $utf8NoBom)

    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--sign-manifest `"$mPath`" --key `"$keyPrefix.key`"" | Out-Null
    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--verify-manifest `"$mPath`" --pubkey `"$keyPrefix.pub`"" | Out-Null

    # Tampered manifest MUST fail verification
    $tamperedPath = Join-Path $scratch "manifest-tampered.json"
    $signedRaw = [System.IO.File]::ReadAllText($mPath, $utf8NoBom)
    $tamperedRaw = $signedRaw -replace '"patch":\s*1', '"patch": 9'
    [System.IO.File]::WriteAllText($tamperedPath, $tamperedRaw, $utf8NoBom)
    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--verify-manifest `"$tamperedPath`" --pubkey `"$keyPrefix.pub`"" -ExpectFailure | Out-Null

    # Wrong pubkey MUST fail verification
    Invoke-CheckedExe -ExePath $PkgMgrExe -Arguments "--verify-manifest `"$mPath`" --pubkey `"$keyPrefix2.pub`"" -ExpectFailure | Out-Null
    Write-Host "Package Manager 9-component Ed25519 sign/verify + tamper/wrong-key rejection validated."

    # 5. Combine Link headless config & IPC endpoint check
    if (Test-Path $LinkExe) {
        $lbi = Invoke-CheckedExe -ExePath $LinkExe -Arguments "--build-info"
        $lcfg = Join-Path $scratch "link-cfg.json"
        $lhc = Invoke-CheckedExe -ExePath $LinkExe -Arguments "--headless-check --config `"$lcfg`""
        if ($lhc -notmatch 'combine-link headless check ok' -or $lhc -notmatch 'pipe=' -or $lhc -notmatch 'dlive=') {
            throw "Unexpected combine-link --headless-check output: $lhc"
        }
        Write-Host "Combine Link headless check validated ($lbi)."
    } else {
        Write-Host "Combine Link binary not present at $LinkExe; skipping binary headless check."
    }

    # 6. Cargo integration probes (EngineService IPC/TCP loopback, Link<->Console propagation, PkgMgr rollback)
    if (-not $SkipCargoProbes) {
        Invoke-BuildSlotCargo -Label "int-engine-tcp-loopback" -CargoCmd "cargo test --release -p combine-engine --offline service::tests -- --nocapture"
        Invoke-BuildSlotCargo -Label "int-io-tcp-door" -CargoCmd "cargo test --release -p combine-io --offline door_io::tests -- --nocapture"
        Invoke-BuildSlotCargo -Label "int-console-link-pipe" -CargoCmd "cargo test --release -p combine-console --features asio --offline link_midi_pipe_client_roundtrip_tx_rx_and_tlt_ptt_badges -- --nocapture"
        Invoke-BuildSlotCargo -Label "int-link-e2e-prop" -CargoCmd "cargo test --release -p combine-link --offline --test e2e_loopback daemon_bridge_bus_dlive_pipe_ptt_tlt_and_companion_roundtrip -- --nocapture"
        Invoke-BuildSlotCargo -Label "int-link-stage-clock" -CargoCmd "cargo test --release -p combine-link --offline --test e2e_loopback daemon_stage_clock_audio_and_guest_ws_loopback -- --nocapture"
        Invoke-BuildSlotCargo -Label "int-pkgmgr-rollback" -CargoCmd "cargo test --release -p combine-package-manager --offline -- --nocapture"
        Write-Host "All cargo integration probes (EngineService TCP loopback, Link<->Console propagation, Package Manager rollback/manifest) validated."
    } else {
        Write-Host "Cargo integration probes skipped (-SkipCargoProbes)."
    }
}
finally {
    Remove-Item -Recurse -Force $scratch -ErrorAction SilentlyContinue
}
