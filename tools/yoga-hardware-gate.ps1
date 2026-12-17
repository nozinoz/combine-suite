<#
.SYNOPSIS
    Offline-safe, non-destructive Yoga (192.168.0.218) hardware & performance gate script.
.DESCRIPTION
    Checks:
      1. 192.168.0.218 SSH reachability (cleanly reports UNREACHABLE if offline; never hangs).
      2. DECKS keylock / Signalsmith stretch bench CLI args (--build-info, --keylock-bench).
         Never passes --help or -h to decks.exe.
      3. Crate 100k minus-query target (Q-7b <100ms) & 100k indexed sort gate.
      4. Scratch-copy export checks (never touches C:\CrateLibrary or live audio files).
#>
param(
    [string]$YogaIp = "192.168.0.218",
    [string]$YogaHost = "nozzi@192.168.0.218",
    [int]$SshPort = 22,
    [int]$SshTimeoutSec = 3,
    [string]$DecksExe = "apps/decks/app/target/release/decks.exe",
    [string]$CrateExe = "target/release/crate.exe",
    [int]$BenchSeconds = 1,
    [switch]$Run100kMeasure,
    [switch]$DryRun,
    [string]$CargoManifestRoot = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($CargoManifestRoot)) {
    $CargoManifestRoot = $RepoRoot
}
if (-not [System.IO.Path]::IsPathRooted($DecksExe)) { $DecksExe = Join-Path $RepoRoot $DecksExe }
if (-not [System.IO.Path]::IsPathRooted($CrateExe)) { $CrateExe = Join-Path $RepoRoot $CrateExe }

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

$results = [System.Collections.Generic.List[object]]::new()
$failures = 0

function Add-GateResult([string]$Name, [string]$Status, [string]$Detail) {
    $results.Add([pscustomobject]@{
        gate   = $Name
        status = $Status
        detail = $Detail
    })
    if ($Status -eq "FAIL") { $script:failures++ }
}

function Get-MaxMtime([string]$Folder) {
    if (-not (Test-Path $Folder)) { return $null }
    $top = Get-ChildItem -Path $Folder -Recurse -File -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if ($top) { return $top.LastWriteTimeUtc.ToString("o") }
    return "empty"
}

function Invoke-ExeCapture {
    param(
        [string]$ExePath,
        [string]$Arguments,
        [hashtable]$EnvVars = @{},
        [int]$TimeoutMs = 60000
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $ExePath
    $psi.WorkingDirectory = Split-Path -Parent $ExePath
    $psi.Arguments = $Arguments
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    foreach ($k in $EnvVars.Keys) { $psi.EnvironmentVariables[$k] = $EnvVars[$k] }
    $proc = [System.Diagnostics.Process]::Start($psi)
    $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
    $stderrTask = $proc.StandardError.ReadToEndAsync()
    if (-not $proc.WaitForExit($TimeoutMs)) {
        $proc.Kill()
        return [pscustomobject]@{ ExitCode = -1; Stdout = ""; Stderr = "Timed out after ${TimeoutMs}ms" }
    }
    return [pscustomobject]@{
        ExitCode = $proc.ExitCode
        Stdout   = $stdoutTask.GetAwaiter().GetResult().Trim()
        Stderr   = $stderrTask.GetAwaiter().GetResult().Trim()
    }
}

function Invoke-SlotCargo {
    param([string]$Label, [string]$CargoCmd)
    $slotScript = "C:\HvCapture\tools\with-build-slot.ps1"
    if (-not (Test-Path $slotScript)) {
        throw "Mandatory build-slot wrapper not found: $slotScript"
    }
    Push-Location $CargoManifestRoot
    $prevPref = $ErrorActionPreference
    try {
        $ErrorActionPreference = "Continue"
        $out = & powershell -NoProfile -File $slotScript -Label $Label -Run $CargoCmd 2>&1 | Out-String
        return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Output = $out.Trim() }
    } finally {
        $ErrorActionPreference = $prevPref
        Pop-Location
    }
}

Write-Host "============================================================"
Write-Host ("Combine Yoga Hardware Gate {0}" -f ($(if ($DryRun) { "[DRY-RUN]" } else { "[LIVE-SAFE]" })))
Write-Host "Yoga Target: $YogaHost (TCP $YogaIp`:$SshPort)"
Write-Host "============================================================"

$crateLibBefore = Get-MaxMtime "C:\CrateLibrary"
$scratch = Join-Path $env:TEMP ("combine-yoga-gate-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Force -Path $scratch | Out-Null

try {
    # ---------------- 1. Yoga SSH Reachability (non-blocking, offline-safe) ----------------
    $tcpReachable = $false
    $tcpReason = ""
    try {
        $client = New-Object System.Net.Sockets.TcpClient
        $ar = $client.BeginConnect($YogaIp, $SshPort, $null, $null)
        $connected = $ar.AsyncWaitHandle.WaitOne(($SshTimeoutSec * 1000), $false)
        if ($connected -and $client.Connected) {
            $client.EndConnect($ar)
            $tcpReachable = $true
        } else {
            $tcpReason = "TCP connect timed out after ${SshTimeoutSec}s"
        }
        $client.Close()
    } catch {
        $tcpReason = $_.Exception.Message
    }

    if ($tcpReachable) {
        $prevPref = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        $sshOut = & ssh -o BatchMode=yes -o ConnectTimeout=$SshTimeoutSec $YogaHost "echo YOGA_OK" 2>&1 | Out-String
        $sshCode = $LASTEXITCODE
        $ErrorActionPreference = $prevPref
        if ($sshCode -eq 0 -and $sshOut -match "YOGA_OK") {
            Add-GateResult "yoga-ssh-reachability" "REACHABLE" "SSH authenticated to $YogaHost ($YogaIp`:$SshPort)"
        } else {
            Add-GateResult "yoga-ssh-reachability" "UNREACHABLE" "TCP $YogaIp`:$SshPort open, SSH BatchMode exit=$sshCode ($($sshOut.Trim()))"
        }
    } else {
        Add-GateResult "yoga-ssh-reachability" "UNREACHABLE" "Offline/unreachable at $YogaIp`:$SshPort ($tcpReason)"
    }

    # ---------------- 2. DECKS Keylock / Stretch Bench CLI Args ----------------
    if (-not (Test-Path $DecksExe)) {
        Add-GateResult "decks-keylock-bench-cli" "FAIL" "decks.exe not found at $DecksExe"
    } else {
        $bi = Invoke-ExeCapture -ExePath $DecksExe -Arguments "--build-info"
        if ($bi.ExitCode -ne 0 -or $bi.Stdout -notmatch 'version=') {
            Add-GateResult "decks-build-info" "FAIL" "exit=$($bi.ExitCode) out=$($bi.Stdout) err=$($bi.Stderr)"
        } else {
            Add-GateResult "decks-build-info" "PASS" $bi.Stdout
        }

        # Validate CLI arg parser rejects bogus stretch engine cleanly (never pass --help/-h to decks.exe)
        $badArg = Invoke-ExeCapture -ExePath $DecksExe -Arguments "--keylock-bench bogus_engine 1"
        $badOk = ($badArg.ExitCode -eq 2) -and (($badArg.Stderr + $badArg.Stdout) -match 'signalsmith, rubberband or both')
        Add-GateResult "decks-keylock-cli-args" $(if ($badOk) { "PASS" } else { "FAIL" }) "invalid-engine exit=$($badArg.ExitCode) msg=$($badArg.Stderr)"

        if ($DryRun) {
            Add-GateResult "decks-keylock-bench-smoke" "PASS" "[DRY-RUN] Verified --keylock-bench CLI contract (`signalsmith|rubberband|both <secs>`)"
        } else {
            $kb = Invoke-ExeCapture -ExePath $DecksExe -Arguments "--keylock-bench signalsmith $BenchSeconds" -TimeoutMs 120000
            $kbOk = ($kb.ExitCode -eq 0) -and ($kb.Stdout -match '== Signalsmith Stretch ==') -and ($kb.Stdout -match 'engine underruns 0')
            $summaryLine = ($kb.Stdout -split "`n" | Where-Object { $_ -match 'callback mean' } | Select-Object -First 1)
            Add-GateResult "decks-keylock-bench-smoke" $(if ($kbOk) { "PASS" } else { "FAIL" }) "exit=$($kb.ExitCode) $summaryLine"
        }
    }

    # ---------------- 3. Crate 100k Minus-Query Target (Q-7b <100ms) ----------------
    if (-not (Test-Path $CrateExe)) {
        Add-GateResult "crate-build-info" "FAIL" "crate.exe not found at $CrateExe"
    } else {
        $cbi = Invoke-ExeCapture -ExePath $CrateExe -Arguments "--build-info"
        Add-GateResult "crate-build-info" $(if ($cbi.ExitCode -eq 0) { "PASS" } else { "FAIL" }) $cbi.Stdout
    }

    $importRunPath = Join-Path $CargoManifestRoot "apps\crate\src\import_run.rs"
    $hasQ7bContract = $false
    if (Test-Path $importRunPath) {
        $irText = Get-Content -Raw $importRunPath
        $hasQ7bContract = ($irText -match '-genre:house year:>2000') -and ($irText -match 'from_millis\(100\)')
    }
    if ($DryRun) {
        Add-GateResult "crate-100k-q7b-target" $(if ($hasQ7bContract) { "PASS" } else { "FAIL" }) "[DRY-RUN] Q-7b <100ms minus-query contract verified in import_run.rs (Run100kMeasure=$Run100kMeasure)"
    } else {
        $lib100k = Invoke-SlotCargo -Label "yoga-gate-100k-sort" -CargoCmd "cargo test --release -p combine_library --offline fifty_rows_from_a_hundred_thousand_songs_in_under_20_ms_on_an_indexed_sort -- --nocapture"
        $libOk = ($lib100k.ExitCode -eq 0) -and ($lib100k.Output -match '1 passed; 0 failed')
        Add-GateResult "crate-100k-indexed-sort" $(if ($libOk) { "PASS" } else { "FAIL" }) "combine_library 100k indexed sort (<20ms) exit=$($lib100k.ExitCode)"

        if ($Run100kMeasure) {
            $m100k = Invoke-SlotCargo -Label "yoga-gate-100k-q7b" -CargoCmd "set CRATE_MEASURE_100K=1&& cargo test --release -p crate --offline measure_the_100k_import -- --nocapture"
            $mOk = ($m100k.ExitCode -eq 0) -and ($m100k.Output -match '1 passed; 0 failed')
            Add-GateResult "crate-100k-q7b-target" $(if ($mOk) { "PASS" } else { "FAIL" }) "CRATE_MEASURE_100K=1 Q-7b <100ms minus-query exit=$($m100k.ExitCode)"
        } else {
            $qTest = Invoke-SlotCargo -Label "yoga-gate-query-minus" -CargoCmd "cargo test --release -p combine_library --offline search_count_playlist_filter_playlist_page_and_parse_query -- --nocapture"
            $cqTest = Invoke-SlotCargo -Label "yoga-gate-combine-query" -CargoCmd "cargo test --release -p combine-query --offline -- --nocapture"
            $qOk = ($qTest.ExitCode -eq 0) -and ($cqTest.ExitCode -eq 0) -and $hasQ7bContract
            Add-GateResult "crate-100k-q7b-target" $(if ($qOk) { "PASS" } else { "FAIL" }) "combine_library+combine-query exit=$($qTest.ExitCode)/$($cqTest.ExitCode) + Q-7b <100ms contract=$hasQ7bContract (pass -Run100kMeasure for full 100k NML run)"
        }
    }

    # ---------------- 4. Scratch-Copy Export Checks ----------------
    $scratchLib = Join-Path $scratch "crate-lib"
    New-Item -ItemType Directory -Force -Path $scratchLib | Out-Null
    $expShot = Join-Path $scratch "crate-export-scratch.png"

    if (Test-Path $CrateExe) {
        $expRes = Invoke-ExeCapture -ExePath $CrateExe -Arguments "--screenshot `"$expShot`"" -EnvVars @{
            "CRATE_LIBRARY_DIR"       = $scratchLib
            "CRATE_SHOT_PAGE_EXPORT"  = "1"
            "CRATE_SHOT_EXPORT_GIG"   = "1"
            "CRATE_SHOT_EXPORT_STICK" = "1"
        }
        $expOk = ($expRes.ExitCode -eq 0) -and (Test-Path $expShot) -and ((Get-Item $expShot).Length -gt 5000)
        Add-GateResult "crate-scratch-export-ui" $(if ($expOk) { "PASS" } else { "FAIL" }) "scratch export screenshot exit=$($expRes.ExitCode) bytes=$(if (Test-Path $expShot) { (Get-Item $expShot).Length } else { 0 })"
    }

    if ($DryRun) {
        Add-GateResult "crate-scratch-export-write" "PASS" "[DRY-RUN] Scratch-copy export_write::tests skipped in dry-run"
    } else {
        $expCargo = Invoke-SlotCargo -Label "yoga-gate-export-write" -CargoCmd "cargo test --release -p crate --offline export_write::tests -- --nocapture"
        $expCargoOk = ($expCargo.ExitCode -eq 0) -and ($expCargo.Output -match '0 failed')
        Add-GateResult "crate-scratch-export-write" $(if ($expCargoOk) { "PASS" } else { "FAIL" }) "crate export_write::tests exit=$($expCargo.ExitCode)"
    }

    $crateLibAfter = Get-MaxMtime "C:\CrateLibrary"
    $untouched = ($crateLibBefore -eq $crateLibAfter)
    Add-GateResult "crate-library-untouched" $(if ($untouched) { "PASS" } else { "FAIL" }) "C:\CrateLibrary mtime unchanged ($crateLibAfter)"
}
finally {
    Remove-Item -Path $scratch -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host ($results | Format-Table -AutoSize | Out-String)
Write-Host "Yoga Hardware Gate finished (failures=$failures)"
if ($failures -gt 0) { exit 1 }
exit 0
