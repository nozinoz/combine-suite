<#
.SYNOPSIS
    Layer 1 UI/UX automated functional smoke test & screenshot capture harness.
.DESCRIPTION
    Tests Combine Package Manager (JS syntax + Edge headless DOM/render),
    Combine Crate (unpackaged zip launch against a scratch CRATE_LIBRARY + 6 screens),
    DECKS (unpackaged zip launch + 2-deck & 4-deck mixer captures),
    and Combine Console (unpackaged zip launch + --build-info & demo monitor capture).
#>
param(
    [string]$OutDir = "C:\Users\nosta\.gemini\antigravity\brain\e6a1c41d-d5bc-4b7e-894e-31742ac285bc\scratch\ui-ux-run",
    [ValidateSet("all", "package-manager", "crate", "decks", "console", "link", "kit", "trellis", "assist", "synth")]
    [string]$Component = "all"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$TempRoot = Join-Path $env:TEMP ("combine-ux-test-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Force -Path $TempRoot | Out-Null

$results = [System.Collections.Generic.List[object]]::new()
$failures = 0

function Add-Result($Name, $Ok, $Path, $Detail) {
    $bytes = if ($Path -and (Test-Path $Path)) { (Get-Item $Path).Length } else { 0 }
    $results.Add([pscustomobject]@{
        name   = $Name
        status = if ($Ok) { "PASS" } else { "FAIL" }
        path   = $Path
        bytes  = $bytes
        detail = $Detail
    })
    if (-not $Ok) { $script:failures++ }
}

try {
    # ---------------- 1. Package Manager ----------------
    if ($Component -eq "all" -or $Component -eq "package-manager") {
        $htmlPath = Join-Path $RepoRoot "apps\package-manager\ui\index.html"
        $html = Get-Content -Raw $htmlPath
        if ($html -match '(?s)<script>(.*?)</script>') {
            $jsFile = Join-Path $TempRoot "pkg_check.js"
            Set-Content -Path $jsFile -Value $Matches[1]
            node --check $jsFile 2>&1 | Out-Null
            Add-Result "pkg-mgr-js-syntax" ($LASTEXITCODE -eq 0) $null "node --check exit $LASTEXITCODE"
        } else {
            Add-Result "pkg-mgr-js-syntax" $false $null "No <script> block found"
        }

        $edge = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
        if (Test-Path $edge) {
            $pkgShot = Join-Path $OutDir "pkg-mgr.png"
            $uri = "file:///" + ($htmlPath -replace '\\', '/')
            $prevPref = $ErrorActionPreference
            $ErrorActionPreference = "Continue"
            & $edge --headless --disable-gpu --log-level=3 --virtual-time-budget=2000 --window-size=1024,720 --screenshot="$pkgShot" $uri 2>$null | Out-Null
            $ErrorActionPreference = $prevPref
            $ok = (Test-Path $pkgShot) -and ((Get-Item $pkgShot).Length -gt 5000)
            Add-Result "pkg-mgr-dom-render" $ok $pkgShot "Headless Edge screenshot captured"
        } else {
            Add-Result "pkg-mgr-dom-render" $false $null "msedge.exe not found"
        }
    }

    # ---------------- 2. Combine Crate ----------------
    if ($Component -eq "all" -or $Component -eq "crate") {
        $crateZip = Get-ChildItem (Join-Path $RepoRoot "target\release\crate-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $crateZip) {
            Add-Result "crate-zip-locate" $false $null "No crate-v*-win64.zip found in target/release"
        } else {
            $crateDir = Join-Path $TempRoot "crate"
            $crateLib = Join-Path $TempRoot "crate-lib"
            New-Item -ItemType Directory -Force -Path $crateLib | Out-Null
            Expand-Archive -Path $crateZip.FullName -DestinationPath $crateDir -Force
            $crateExe = Join-Path $crateDir "crate.exe"

            $shots = @(
                @{ name = "crate-home";     file = "crate-home.png";     env = @{ CRATE_SHOT_PAGE_HOME = "1" } },
                @{ name = "crate-library";  file = "crate-library.png";  env = @{} },
                @{ name = "crate-getmusic"; file = "crate-getmusic.png"; env = @{ CRATE_SHOT_PAGE_GETMUSIC = "1" } },
                @{ name = "crate-gigs";     file = "crate-gigs.png";     env = @{ CRATE_SHOT_PAGE_GIGS = "1" } },
                @{ name = "crate-export";       file = "crate-export.png";       env = @{ CRATE_SHOT_PAGE_EXPORT = "1" } },
                @{ name = "crate-editor";       file = "crate-editor.png";       env = @{ CRATE_SHOT_BOARD = "1"; CRATE_SHOT_EDITOR = "1"; CRATE_SHOT_EDITOR_SAMPLE = "1"; CRATE_SHOT_EDITOR_WAVE = "1"; CRATE_SHOT_EDITOR_TAB = "loops" } },
                @{ name = "crate-editor-stems"; file = "crate-editor-stems.png"; env = @{ CRATE_SHOT_BOARD = "1"; CRATE_SHOT_EDITOR = "1"; CRATE_SHOT_EDITOR_SAMPLE = "1"; CRATE_SHOT_EDITOR_WAVE = "1"; CRATE_SHOT_EDITOR_TAB = "stems" } },
                @{ name = "crate-mashup";       file = "crate-mashup.png";       env = @{ CRATE_SHOT_PAGE_MASHUP = "1"; CRATE_SHOT_MASHUP_SAMPLE = "1" } },
                @{ name = "crate-prefs";        file = "crate-prefs.png";        env = @{ CRATE_SHOT_PAGE_PREFS = "1" } },
                @{ name = "crate-recordings";   file = "crate-recordings.png";   env = @{ CRATE_SHOT_PAGE_RECORDINGS = "1" } }
            )

            foreach ($s in $shots) {
                $png = Join-Path $OutDir $s.file
                $psi = New-Object System.Diagnostics.ProcessStartInfo
                $psi.FileName = $crateExe
                $psi.WorkingDirectory = $crateDir
                $psi.Arguments = "--screenshot `"$png`""
                $psi.UseShellExecute = $false
                $psi.CreateNoWindow = $true
                $psi.EnvironmentVariables["CRATE_LIBRARY_DIR"] = $crateLib
                foreach ($k in $s.env.Keys) { $psi.EnvironmentVariables[$k] = $s.env[$k] }
                $proc = [System.Diagnostics.Process]::Start($psi)
                $exited = $proc.WaitForExit(30000)
                if (-not $exited) { $proc.Kill(); Add-Result $s.name $false $png "Timed out after 30s"; continue }
                $ok = ($proc.ExitCode -eq 0) -and (Test-Path $png) -and ((Get-Item $png).Length -gt 5000)
                Add-Result $s.name $ok $png "exit=$($proc.ExitCode)"
            }
        }
    }

    # ---------------- 3. DECKS ----------------
    if ($Component -eq "all" -or $Component -eq "decks") {
        $decksZip = Get-ChildItem (Join-Path $RepoRoot "apps\decks\runs\decks-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $decksZip) {
            Add-Result "decks-zip-locate" $false $null "No decks-v*-win64.zip found in apps/decks/runs"
        } else {
            $decksDir = Join-Path $TempRoot "decks"
            Expand-Archive -Path $decksZip.FullName -DestinationPath $decksDir -Force
            $decksExe = Join-Path $decksDir "decks.exe"

            $dshots = @(
                @{ name = "decks-mixer-2deck"; file = "decks-mixer-2deck.png"; args = "--decks 2 --screenshot" },
                @{ name = "decks-mixer-4deck"; file = "decks-mixer-4deck.png"; args = "--decks 4 --screenshot" }
            )
            foreach ($s in $dshots) {
                $png = Join-Path $OutDir $s.file
                $psi = New-Object System.Diagnostics.ProcessStartInfo
                $psi.FileName = $decksExe
                $psi.WorkingDirectory = $decksDir
                $psi.Arguments = "$($s.args) `"$png`""
                $psi.UseShellExecute = $false
                $psi.CreateNoWindow = $true
                $proc = [System.Diagnostics.Process]::Start($psi)
                $exited = $proc.WaitForExit(30000)
                if (-not $exited) { $proc.Kill(); Add-Result $s.name $false $png "Timed out after 30s"; continue }
                $ok = ($proc.ExitCode -eq 0) -and (Test-Path $png) -and ((Get-Item $png).Length -gt 5000)
                Add-Result $s.name $ok $png "exit=$($proc.ExitCode)"
            }
        }
    }

    # ---------------- 4. Combine Console ----------------
    if ($Component -eq "all" -or $Component -eq "console") {
        $consoleZip = Get-ChildItem (Join-Path $RepoRoot "target\release\console-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $consoleZip) {
            Add-Result "console-zip-locate" $false $null "No console-v*-win64.zip found in target/release"
        } else {
            $consoleDir = Join-Path $TempRoot "console"
            Expand-Archive -Path $consoleZip.FullName -DestinationPath $consoleDir -Force
            $consoleExe = Join-Path $consoleDir "console.exe"

            & $consoleExe --build-info 2>&1 | Out-Null
            Add-Result "console-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"

            $cPng = Join-Path $OutDir "console-main.png"
            $psi = New-Object System.Diagnostics.ProcessStartInfo
            $psi.FileName = $consoleExe
            $psi.WorkingDirectory = $consoleDir
            $psi.Arguments = "--screenshot `"$cPng`" --demo"
            $psi.UseShellExecute = $false
            $psi.CreateNoWindow = $true
            $proc = [System.Diagnostics.Process]::Start($psi)
            $exited = $proc.WaitForExit(30000)
            if (-not $exited) {
                $proc.Kill()
                Add-Result "console-main" $false $cPng "Timed out after 30s"
            } else {
                $ok = ($proc.ExitCode -eq 0) -and (Test-Path $cPng) -and ((Get-Item $cPng).Length -gt 5000)
                Add-Result "console-main" $ok $cPng "exit=$($proc.ExitCode)"
            }
        }
    }

    # ---------------- 5. Combine Link ----------------
    if ($Component -eq "all" -or $Component -eq "link") {
        $linkZip = Get-ChildItem (Join-Path $RepoRoot "target\release\link-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $linkZip) {
            Add-Result "link-zip-locate" $false $null "No link-v*-win64.zip found in target/release"
        } else {
            $linkDir = Join-Path $TempRoot "link"
            Expand-Archive -Path $linkZip.FullName -DestinationPath $linkDir -Force
            $linkExe = Join-Path $linkDir "combine-link.exe"
            $linkCfg = Join-Path $TempRoot "link-hc.json"

            & $linkExe --build-info 2>&1 | Out-Null
            Add-Result "link-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"

            & $linkExe --headless-check --config $linkCfg 2>&1 | Out-Null
            Add-Result "link-headless-check" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
        }
    }

    # ---------------- 6. Combine Kit ----------------
    if ($Component -eq "all" -or $Component -eq "kit") {
        $kitZip = Get-ChildItem (Join-Path $RepoRoot "target\release\kit-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $kitZip) {
            Add-Result "kit-zip-locate" $false $null "No kit-v*-win64.zip found in target/release"
        } else {
            $kitDir = Join-Path $TempRoot "kit"
            Expand-Archive -Path $kitZip.FullName -DestinationPath $kitDir -Force
            $kitExe = Join-Path $kitDir "combine-kit.exe"
            & $kitExe --build-info 2>&1 | Out-Null
            Add-Result "kit-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            & $kitExe --bench --json 2>&1 | Out-Null
            Add-Result "kit-bench-json" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $kPng = Join-Path $OutDir "kit-main.png"
            $psi = New-Object System.Diagnostics.ProcessStartInfo
            $psi.FileName = $kitExe
            $psi.WorkingDirectory = $kitDir
            $psi.Arguments = "--screenshot `"$kPng`""
            $psi.UseShellExecute = $false
            $psi.CreateNoWindow = $true
            $proc = [System.Diagnostics.Process]::Start($psi)
            $exited = $proc.WaitForExit(30000)
            if (-not $exited) { $proc.Kill(); Add-Result "kit-main" $false $kPng "Timed out after 30s" }
            else {
                $ok = ($proc.ExitCode -eq 0) -and (Test-Path $kPng) -and ((Get-Item $kPng).Length -gt 5000)
                Add-Result "kit-main" $ok $kPng "exit=$($proc.ExitCode)"
            }
        }
    }

    # ---------------- 7. Trellis ----------------
    if ($Component -eq "all" -or $Component -eq "trellis") {
        $trellisZip = Get-ChildItem (Join-Path $RepoRoot "target\release\trellis-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $trellisZip) {
            Add-Result "trellis-zip-locate" $false $null "No trellis-v*-win64.zip found in target/release"
        } else {
            $trellisDir = Join-Path $TempRoot "trellis"
            Expand-Archive -Path $trellisZip.FullName -DestinationPath $trellisDir -Force
            $trellisExe = Join-Path $trellisDir "trellis.exe"
            & $trellisExe --build-info 2>&1 | Out-Null
            Add-Result "trellis-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $tPng = Join-Path $OutDir "trellis-main.png"
            $psi = New-Object System.Diagnostics.ProcessStartInfo
            $psi.FileName = $trellisExe
            $psi.WorkingDirectory = $trellisDir
            $psi.Arguments = "--screenshot `"$tPng`""
            $psi.UseShellExecute = $false
            $psi.CreateNoWindow = $true
            $proc = [System.Diagnostics.Process]::Start($psi)
            $exited = $proc.WaitForExit(30000)
            if (-not $exited) { $proc.Kill(); Add-Result "trellis-main" $false $tPng "Timed out after 30s" }
            else {
                $ok = ($proc.ExitCode -eq 0) -and (Test-Path $tPng) -and ((Get-Item $tPng).Length -gt 5000)
                Add-Result "trellis-main" $ok $tPng "exit=$($proc.ExitCode)"
            }
        }
    }

    # ---------------- 8. Combine Assist ----------------
    if ($Component -eq "all" -or $Component -eq "assist") {
        $assistZip = Get-ChildItem (Join-Path $RepoRoot "target\release\assist-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $assistZip) {
            Add-Result "assist-zip-locate" $false $null "No assist-v*-win64.zip found in target/release"
        } else {
            $assistDir = Join-Path $TempRoot "assist"
            Expand-Archive -Path $assistZip.FullName -DestinationPath $assistDir -Force
            $assistExe = Join-Path $assistDir "combine-assist.exe"
            & $assistExe --build-info 2>&1 | Out-Null
            Add-Result "assist-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $aPng = Join-Path $OutDir "assist-main.png"
            $psi = New-Object System.Diagnostics.ProcessStartInfo
            $psi.FileName = $assistExe
            $psi.WorkingDirectory = $assistDir
            $psi.Arguments = "--demo --screenshot `"$aPng`""
            $psi.UseShellExecute = $false
            $psi.CreateNoWindow = $true
            $proc = [System.Diagnostics.Process]::Start($psi)
            $exited = $proc.WaitForExit(30000)
            if (-not $exited) { $proc.Kill(); Add-Result "assist-main" $false $aPng "Timed out after 30s" }
            else {
                $ok = ($proc.ExitCode -eq 0) -and (Test-Path $aPng) -and ((Get-Item $aPng).Length -gt 5000)
                Add-Result "assist-main" $ok $aPng "exit=$($proc.ExitCode)"
            }
        }
    }

    # ---------------- 9. Combine Synth ----------------
    if ($Component -eq "all" -or $Component -eq "synth") {
        $synthZip = Get-ChildItem (Join-Path $RepoRoot "target\release\synth-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $synthZip) {
            Add-Result "synth-zip-locate" $false $null "No synth-v*-win64.zip found in target/release"
        } else {
            $synthDir = Join-Path $TempRoot "synth"
            Expand-Archive -Path $synthZip.FullName -DestinationPath $synthDir -Force
            $synthExe = Join-Path $synthDir "synth.exe"
            & $synthExe --build-info 2>&1 | Out-Null
            Add-Result "synth-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $sPng = Join-Path $OutDir "synth-main.png"
            $psi = New-Object System.Diagnostics.ProcessStartInfo
            $psi.FileName = $synthExe
            $psi.WorkingDirectory = $synthDir
            $psi.Arguments = "--demo --screenshot `"$sPng`""
            $psi.UseShellExecute = $false
            $psi.CreateNoWindow = $true
            $proc = [System.Diagnostics.Process]::Start($psi)
            $exited = $proc.WaitForExit(30000)
            if (-not $exited) { $proc.Kill(); Add-Result "synth-main" $false $sPng "Timed out after 30s" }
            else {
                $ok = ($proc.ExitCode -eq 0) -and (Test-Path $sPng) -and ((Get-Item $sPng).Length -gt 5000)
                Add-Result "synth-main" $ok $sPng "exit=$($proc.ExitCode)"
            }
        }
    }
} finally {
    Remove-Item -Path $TempRoot -Recurse -Force -ErrorAction SilentlyContinue
}

$summary = [pscustomobject]@{
    timestamp = (Get-Date).ToString("o")
    component = $Component
    failures  = $failures
    results   = $results
}
$summaryPath = Join-Path $OutDir "summary.json"
$summary | ConvertTo-Json -Depth 5 | Set-Content -Path $summaryPath
Write-Host ($results | Format-Table -AutoSize | Out-String)
Write-Host "Summary written to $summaryPath (failures=$failures)"
if ($failures -gt 0) { exit 1 }
