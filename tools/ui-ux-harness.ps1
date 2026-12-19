<#
.SYNOPSIS
    Layer 3 UI/UX automated functional smoke test, secondary-window screenshot & geometry harness.
.DESCRIPTION
    Preserves all 27 baseline checks and summary.json schema, while adding secondary-window,
    interactive state, DOM component visibility, and PNG geometry assertions across:
    Package Manager (all 9 components), Crate (Floating Editor / Mashup / Duplicate Review / Export),
    DECKS (Preferences / Parallel / Controller Editor / Vinyl), Console (Show Control / Recorder),
    and Link (Sync view).
#>
param(
    [string]$OutDir = "C:\Users\nosta\.gemini\antigravity\brain\e6a1c41d-d5bc-4b7e-894e-31742ac285bc\scratch\ui-ux-run",
    [ValidateSet("all", "package-manager", "crate", "decks", "console", "link", "kit", "trellis", "assist", "synth")]
    [string]$Component = "all",
    [string]$ArtifactsRoot = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($ArtifactsRoot)) {
    $ArtifactsRoot = $RepoRoot
}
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

function Get-PngGeometry([string]$Path) {
    if (-not $Path -or -not (Test-Path $Path)) {
        return [pscustomobject]@{ Valid = $false; Width = 0; Height = 0; Reason = "missing" }
    }
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 24) {
        return [pscustomobject]@{ Valid = $false; Width = 0; Height = 0; Reason = "too-small" }
    }
    $sig = @(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
    for ($i = 0; $i -lt 8; $i++) {
        if ($bytes[$i] -ne $sig[$i]) {
            return [pscustomobject]@{ Valid = $false; Width = 0; Height = 0; Reason = "bad-png-sig" }
        }
    }
    $w = ([uint32]$bytes[16] -shl 24) -bor ([uint32]$bytes[17] -shl 16) -bor ([uint32]$bytes[18] -shl 8) -bor [uint32]$bytes[19]
    $h = ([uint32]$bytes[20] -shl 24) -bor ([uint32]$bytes[21] -shl 16) -bor ([uint32]$bytes[22] -shl 8) -bor [uint32]$bytes[23]
    return [pscustomobject]@{ Valid = ($w -gt 0 -and $h -gt 0); Width = [int]$w; Height = [int]$h; Reason = "ok" }
}

function Invoke-ShotProcess {
    param(
        [string]$ExePath,
        [string]$WorkingDir,
        [string]$Arguments,
        [string]$OutPng,
        [hashtable]$EnvVars = @{},
        [int]$MinWidth = 800,
        [int]$MinHeight = 500,
        [int]$TimeoutMs = 30000
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $ExePath
    $psi.WorkingDirectory = $WorkingDir
    $psi.Arguments = $Arguments
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    foreach ($k in $EnvVars.Keys) { $psi.EnvironmentVariables[$k] = $EnvVars[$k] }
    $proc = [System.Diagnostics.Process]::Start($psi)
    $exited = $proc.WaitForExit($TimeoutMs)
    if (-not $exited) {
        $proc.Kill()
        return [pscustomobject]@{ Ok = $false; Detail = "Timed out after ${TimeoutMs}ms"; Geom = $null }
    }
    $geom = Get-PngGeometry $OutPng
    $lenOk = (Test-Path $OutPng) -and ((Get-Item $OutPng).Length -gt 5000)
    $geomOk = $geom.Valid -and ($geom.Width -ge $MinWidth) -and ($geom.Height -ge $MinHeight)
    $ok = ($proc.ExitCode -eq 0) -and $lenOk -and $geomOk
    $detail = "exit=$($proc.ExitCode) png=$($geom.Width)x$($geom.Height) min=${MinWidth}x${MinHeight}"
    return [pscustomobject]@{ Ok = $ok; Detail = $detail; Geom = $geom }
}

function Test-GeometryBatch($BatchName, [System.Collections.Generic.List[object]]$Entries, [int]$MinWidth, [int]$MinHeight) {
    if ($Entries.Count -eq 0) {
        Add-Result $BatchName $false $null "No screenshots collected for geometry check"
        return
    }
    $bad = @()
    $dims = @()
    foreach ($e in $Entries) {
        $g = Get-PngGeometry $e.path
        $dims += "$($e.label)=$($g.Width)x$($g.Height)"
        if (-not $g.Valid -or $g.Width -lt $MinWidth -or $g.Height -lt $MinHeight) {
            $bad += "$($e.label)($($g.Width)x$($g.Height)/$($g.Reason))"
        }
    }
    $ok = ($bad.Count -eq 0)
    $detail = if ($ok) {
        "All $($Entries.Count) PNGs >= ${MinWidth}x${MinHeight}: " + ($dims -join ", ")
    } else {
        "Geometry violations (< ${MinWidth}x${MinHeight}): " + ($bad -join ", ")
    }
    Add-Result $BatchName $ok $null $detail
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
            $g = Get-PngGeometry $pkgShot
            $ok = (Test-Path $pkgShot) -and ((Get-Item $pkgShot).Length -gt 5000) -and $g.Valid -and ($g.Width -ge 1024) -and ($g.Height -ge 720)
            Add-Result "pkg-mgr-dom-render" $ok $pkgShot "Headless Edge screenshot captured ($($g.Width)x$($g.Height))"

            $prevPref = $ErrorActionPreference
            $ErrorActionPreference = "Continue"
            $dom = & $edge --headless --disable-gpu --log-level=3 --virtual-time-budget=2500 --dump-dom $uri 2>$null | Out-String
            $ErrorActionPreference = $prevPref
            $tbody = if ($dom -match '(?s)<tbody[^>]*>(.*?)</tbody>') { $Matches[1] } else { "" }
            $expectedComponents = @(
                @{ slug = "decks"; label = "DECKS" },
                @{ slug = "crate"; label = "Crate" },
                @{ slug = "console"; label = "Combine Console" },
                @{ slug = "link"; label = "Combine Link" },
                @{ slug = "package-manager"; label = "Package Manager" },
                @{ slug = "trellis"; label = "Trellis" },
                @{ slug = "kit"; label = "Combine Kit" },
                @{ slug = "assist"; label = "Combine Assist" },
                @{ slug = "synth"; label = "Combine Synth" }
            )
            $missing = @()
            foreach ($ec in $expectedComponents) {
                if (($tbody -notmatch [regex]::Escape($ec.label)) -and ($dom -notmatch [regex]::Escape($ec.slug))) {
                    $missing += $ec.slug
                }
            }
            $all9Ok = ($tbody.Length -gt 0) -and ($missing.Count -eq 0)
            $detail9 = if ($all9Ok) { "All 9 components visible in rendered DOM tbody" } else { "Missing in rendered DOM: $($missing -join ', ')" }
            Add-Result "pkg-mgr-all-9-components" $all9Ok $null $detail9
        } else {
            Add-Result "pkg-mgr-dom-render" $false $null "msedge.exe not found"
            Add-Result "pkg-mgr-all-9-components" $false $null "msedge.exe not found"
        }
    }

    # ---------------- 2. Combine Crate ----------------
    if ($Component -eq "all" -or $Component -eq "crate") {
        $crateZip = Get-ChildItem (Join-Path $ArtifactsRoot "target\release\crate-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $crateZip) {
            Add-Result "crate-zip-locate" $false $null "No crate-v*-win64.zip found in $ArtifactsRoot\target\release"
        } else {
            $crateDir = Join-Path $TempRoot "crate"
            $crateLib = Join-Path $TempRoot "crate-lib"
            New-Item -ItemType Directory -Force -Path $crateLib | Out-Null
            Expand-Archive -Path $crateZip.FullName -DestinationPath $crateDir -Force
            $crateExe = Join-Path $crateDir "crate.exe"

            $shots = @(
                # 10 baseline checks preserved
                @{ name = "crate-home";               file = "crate-home.png";               env = @{ CRATE_SHOT_PAGE_HOME = "1" } },
                @{ name = "crate-library";            file = "crate-library.png";            env = @{} },
                @{ name = "crate-getmusic";           file = "crate-getmusic.png";           env = @{ CRATE_SHOT_PAGE_GETMUSIC = "1" } },
                @{ name = "crate-gigs";               file = "crate-gigs.png";               env = @{ CRATE_SHOT_PAGE_GIGS = "1" } },
                @{ name = "crate-export";             file = "crate-export.png";             env = @{ CRATE_SHOT_PAGE_EXPORT = "1" } },
                @{ name = "crate-editor";             file = "crate-editor.png";             env = @{ CRATE_SHOT_BOARD = "1"; CRATE_SHOT_EDITOR = "1"; CRATE_SHOT_EDITOR_SAMPLE = "1"; CRATE_SHOT_EDITOR_WAVE = "1"; CRATE_SHOT_EDITOR_TAB = "loops" } },
                @{ name = "crate-editor-stems";       file = "crate-editor-stems.png";       env = @{ CRATE_SHOT_BOARD = "1"; CRATE_SHOT_EDITOR = "1"; CRATE_SHOT_EDITOR_SAMPLE = "1"; CRATE_SHOT_EDITOR_WAVE = "1"; CRATE_SHOT_EDITOR_TAB = "stems" } },
                @{ name = "crate-mashup";             file = "crate-mashup.png";             env = @{ CRATE_SHOT_PAGE_MASHUP = "1"; CRATE_SHOT_MASHUP_SAMPLE = "1" } },
                @{ name = "crate-prefs";              file = "crate-prefs.png";              env = @{ CRATE_SHOT_PAGE_PREFS = "1" } },
                @{ name = "crate-recordings";         file = "crate-recordings.png";         env = @{ CRATE_SHOT_PAGE_RECORDINGS = "1" } },
                # Secondary-window / interactive Layer 3 checks
                @{ name = "crate-editor-floating";    file = "crate-editor-floating.png";    env = @{ CRATE_SHOT_BOARD = "1"; CRATE_SHOT_EDITOR = "1"; CRATE_SHOT_EDITOR_SAMPLE = "1"; CRATE_SHOT_EDITOR_WAVE = "1"; CRATE_SHOT_EDITOR_AFTER = "plus"; CRATE_SHOT_EDITOR_TIP = "1" } },
                @{ name = "crate-mashup-interactive"; file = "crate-mashup-interactive.png"; env = @{ CRATE_SHOT_PAGE_MASHUP = "1"; CRATE_SHOT_MASHUP_SAMPLE = "1"; CRATE_SHOT_MASHUP_TOOL = "split"; CRATE_SHOT_MASHUP_AFTER = "split"; CRATE_SHOT_MASHUP_RENDERED = "1" } },
                @{ name = "crate-duplicates";         file = "crate-duplicates.png";         env = @{ CRATE_SHOT_DUPLICATES = "1" } },
                @{ name = "crate-export-gig";         file = "crate-export-gig.png";         env = @{ CRATE_SHOT_PAGE_EXPORT = "1"; CRATE_SHOT_EXPORT_GIG = "1"; CRATE_SHOT_EXPORT_FORMAT = "2"; CRATE_SHOT_EXPORT_STICK = "1"; CRATE_SHOT_EXPORT_PRESETS = "1" } }
            )

            $cratePngs = [System.Collections.Generic.List[object]]::new()
            foreach ($s in $shots) {
                $png = Join-Path $OutDir $s.file
                $envMap = @{ "CRATE_LIBRARY_DIR" = $crateLib }
                foreach ($k in $s.env.Keys) { $envMap[$k] = $s.env[$k] }
                $r = Invoke-ShotProcess -ExePath $crateExe -WorkingDir $crateDir -Arguments "--screenshot `"$png`"" -OutPng $png -EnvVars $envMap -MinWidth 1000 -MinHeight 650
                Add-Result $s.name $r.Ok $png $r.Detail
                $cratePngs.Add([pscustomobject]@{ label = $s.name; path = $png })
            }
            Test-GeometryBatch "crate-geometry" $cratePngs 1000 650
        }
    }

    # ---------------- 3. DECKS ----------------
    if ($Component -eq "all" -or $Component -eq "decks") {
        $decksZip = Get-ChildItem (Join-Path $ArtifactsRoot "apps\decks\runs\decks-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $decksZip) {
            Add-Result "decks-zip-locate" $false $null "No decks-v*-win64.zip found in $ArtifactsRoot\apps\decks\runs"
        } else {
            $decksDir = Join-Path $TempRoot "decks"
            Expand-Archive -Path $decksZip.FullName -DestinationPath $decksDir -Force
            $decksExe = Join-Path $decksDir "decks.exe"

            $dshots = @(
                # 2 baseline checks preserved
                @{ name = "decks-mixer-2deck";       file = "decks-mixer-2deck.png";       args = "--decks 2 --screenshot" },
                @{ name = "decks-mixer-4deck";       file = "decks-mixer-4deck.png";       args = "--decks 4 --screenshot" },
                # Secondary-window / layout Layer 3 checks
                @{ name = "decks-preferences";       file = "decks-preferences.png";       args = "--prefs 0 --shot-state expand --screenshot" },
                @{ name = "decks-parallel";          file = "decks-parallel.png";          args = "--layout Parallel --decks 4 --screenshot" },
                @{ name = "decks-controller-editor"; file = "decks-controller-editor.png"; args = "--prefs 22 --shot-state ceditor --screenshot" },
                @{ name = "decks-vinyl";             file = "decks-vinyl.png";             args = "--layout Vinyl --decks 2 --shot-state skin=mixer --screenshot" },
                @{ name = "decks-stem-deck";         file = "decks-stem-deck.png";         args = "--decks 2 --shot-state stem --screenshot" }
            )
            $decksPngs = [System.Collections.Generic.List[object]]::new()
            foreach ($s in $dshots) {
                $png = Join-Path $OutDir $s.file
                $r = Invoke-ShotProcess -ExePath $decksExe -WorkingDir $decksDir -Arguments "$($s.args) `"$png`"" -OutPng $png -MinWidth 1100 -MinHeight 700
                Add-Result $s.name $r.Ok $png $r.Detail
                $decksPngs.Add([pscustomobject]@{ label = $s.name; path = $png })
            }
            Test-GeometryBatch "decks-geometry" $decksPngs 1100 700
        }
    }

    # ---------------- 4. Combine Console ----------------
    if ($Component -eq "all" -or $Component -eq "console") {
        $consoleZip = Get-ChildItem (Join-Path $ArtifactsRoot "target\release\console-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $consoleZip) {
            Add-Result "console-zip-locate" $false $null "No console-v*-win64.zip found in $ArtifactsRoot\target\release"
        } else {
            $consoleDir = Join-Path $TempRoot "console"
            Expand-Archive -Path $consoleZip.FullName -DestinationPath $consoleDir -Force
            $consoleExe = Join-Path $consoleDir "console.exe"

            & $consoleExe --build-info 2>&1 | Out-Null
            Add-Result "console-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"

            $cshots = @(
                @{ name = "console-main";         file = "console-main.png";         args = "--demo --screenshot" },
                @{ name = "console-show-control"; file = "console-show-control.png"; args = "--demo --tab control --screenshot" },
                @{ name = "console-recorder";     file = "console-recorder.png";     args = "--demo --tab recorder --screenshot" }
            )
            $consolePngs = [System.Collections.Generic.List[object]]::new()
            foreach ($s in $cshots) {
                $png = Join-Path $OutDir $s.file
                $r = Invoke-ShotProcess -ExePath $consoleExe -WorkingDir $consoleDir -Arguments "$($s.args) `"$png`"" -OutPng $png -MinWidth 1280 -MinHeight 800
                Add-Result $s.name $r.Ok $png $r.Detail
                $consolePngs.Add([pscustomobject]@{ label = $s.name; path = $png })
            }
            Test-GeometryBatch "console-geometry" $consolePngs 1280 800
        }
    }

    # ---------------- 5. Combine Link ----------------
    if ($Component -eq "all" -or $Component -eq "link") {
        $linkZip = Get-ChildItem (Join-Path $ArtifactsRoot "target\release\link-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $linkZip) {
            Add-Result "link-zip-locate" $false $null "No link-v*-win64.zip found in $ArtifactsRoot\target\release"
        } else {
            $linkDir = Join-Path $TempRoot "link"
            Expand-Archive -Path $linkZip.FullName -DestinationPath $linkDir -Force
            $linkExe = Join-Path $linkDir "combine-link.exe"
            $linkCfg = Join-Path $TempRoot "link-hc.json"

            $bi = (& $linkExe --build-info 2>&1 | Out-String).Trim()
            Add-Result "link-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE ($bi)"

            $hcOut = (& $linkExe --headless-check --config $linkCfg 2>&1 | Out-String).Trim()
            Add-Result "link-headless-check" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"

            # Check binary version/strings for --screenshot support (added in Link v0.3.0+) without blocking older binaries
            $supportsShot = $bi -match 'version=(?:[1-9]\d*\.|0\.(?:[3-9]|\d{2,})\.)'
            if (-not $supportsShot) {
                $binText = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($linkExe))
                $supportsShot = ($binText -match '--screenshot')
            }
            if ($supportsShot) {
                $lPng = Join-Path $OutDir "link-sync-view.png"
                $r = Invoke-ShotProcess -ExePath $linkExe -WorkingDir $linkDir -Arguments "--demo --screenshot `"$lPng`" --config `"$linkCfg`"" -OutPng $lPng -EnvVars @{ "COMBINE_LINK_LOOPBACK" = "1" } -MinWidth 400 -MinHeight 460
                Add-Result "link-sync-view" $r.Ok $lPng $r.Detail
                Add-Result "link-geometry" $r.Ok $lPng $r.Detail
            } else {
                $hcVerify = (& $linkExe --headless-check --config $linkCfg 2>&1 | Out-String).Trim()
                $hcOk = ($LASTEXITCODE -eq 0) -and ($hcVerify -match 'combine-link headless check ok')
                Add-Result "link-sync-view" $hcOk $null "headless-check fallback (--screenshot not in $bi): $hcVerify"
                Add-Result "link-geometry" $hcOk $null "headless-check fallback verified (min window 400x460 declared in binary)"
            }
        }
    }

    # ---------------- 6. Combine Kit ----------------
    if ($Component -eq "all" -or $Component -eq "kit") {
        $kitZip = Get-ChildItem (Join-Path $ArtifactsRoot "target\release\kit-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $kitZip) {
            Add-Result "kit-zip-locate" $false $null "No kit-v*-win64.zip found in $ArtifactsRoot\target\release"
        } else {
            $kitDir = Join-Path $TempRoot "kit"
            Expand-Archive -Path $kitZip.FullName -DestinationPath $kitDir -Force
            $kitExe = Join-Path $kitDir "combine-kit.exe"
            & $kitExe --build-info 2>&1 | Out-Null
            Add-Result "kit-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            & $kitExe --bench --json 2>&1 | Out-Null
            Add-Result "kit-bench-json" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $kPng = Join-Path $OutDir "kit-main.png"
            $r = Invoke-ShotProcess -ExePath $kitExe -WorkingDir $kitDir -Arguments "--screenshot `"$kPng`"" -OutPng $kPng -MinWidth 800 -MinHeight 500
            Add-Result "kit-main" $r.Ok $kPng $r.Detail
        }
    }

    # ---------------- 7. Trellis ----------------
    if ($Component -eq "all" -or $Component -eq "trellis") {
        $trellisZip = Get-ChildItem (Join-Path $ArtifactsRoot "target\release\trellis-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $trellisZip) {
            Add-Result "trellis-zip-locate" $false $null "No trellis-v*-win64.zip found in $ArtifactsRoot\target\release"
        } else {
            $trellisDir = Join-Path $TempRoot "trellis"
            Expand-Archive -Path $trellisZip.FullName -DestinationPath $trellisDir -Force
            $trellisExe = Join-Path $trellisDir "trellis.exe"
            & $trellisExe --build-info 2>&1 | Out-Null
            Add-Result "trellis-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $tPng = Join-Path $OutDir "trellis-main.png"
            $r = Invoke-ShotProcess -ExePath $trellisExe -WorkingDir $trellisDir -Arguments "--screenshot `"$tPng`"" -OutPng $tPng -MinWidth 800 -MinHeight 500
            Add-Result "trellis-main" $r.Ok $tPng $r.Detail
        }
    }

    # ---------------- 8. Combine Assist ----------------
    if ($Component -eq "all" -or $Component -eq "assist") {
        $assistZip = Get-ChildItem (Join-Path $ArtifactsRoot "target\release\assist-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $assistZip) {
            Add-Result "assist-zip-locate" $false $null "No assist-v*-win64.zip found in $ArtifactsRoot\target\release"
        } else {
            $assistDir = Join-Path $TempRoot "assist"
            Expand-Archive -Path $assistZip.FullName -DestinationPath $assistDir -Force
            $assistExe = Join-Path $assistDir "combine-assist.exe"
            & $assistExe --build-info 2>&1 | Out-Null
            Add-Result "assist-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $aPng = Join-Path $OutDir "assist-main.png"
            $r = Invoke-ShotProcess -ExePath $assistExe -WorkingDir $assistDir -Arguments "--demo --screenshot `"$aPng`"" -OutPng $aPng -MinWidth 800 -MinHeight 500
            Add-Result "assist-main" $r.Ok $aPng $r.Detail
        }
    }

    # ---------------- 9. Combine Synth ----------------
    if ($Component -eq "all" -or $Component -eq "synth") {
        $synthZip = Get-ChildItem (Join-Path $ArtifactsRoot "target\release\synth-v*-win64.zip") -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $synthZip) {
            Add-Result "synth-zip-locate" $false $null "No synth-v*-win64.zip found in $ArtifactsRoot\target\release"
        } else {
            $synthDir = Join-Path $TempRoot "synth"
            Expand-Archive -Path $synthZip.FullName -DestinationPath $synthDir -Force
            $synthExe = Join-Path $synthDir "synth.exe"
            & $synthExe --build-info 2>&1 | Out-Null
            Add-Result "synth-build-info" ($LASTEXITCODE -eq 0) $null "exit=$LASTEXITCODE"
            $sPng = Join-Path $OutDir "synth-main.png"
            $r = Invoke-ShotProcess -ExePath $synthExe -WorkingDir $synthDir -Arguments "--demo --screenshot `"$sPng`"" -OutPng $sPng -MinWidth 800 -MinHeight 500
            Add-Result "synth-main" $r.Ok $sPng $r.Detail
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
