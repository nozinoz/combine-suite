<#
.SYNOPSIS
  Build Harvesta with ASIO and publish it as a GitHub release, where the app's update checker
  finds it (app/src/update.rs).

.DESCRIPTION
  The version is the one in app/Cargo.toml; CHANGELOG.md must have its "## vX.Y" section, whose
  bullets become the release notes. The script:
    1. checks the tree is clean and the tag vX.Y is new,
    2. builds the release exe with ASIO (tools\asio-probe\build-asio.ps1, needs the local SDK),
    3. writes harvesta-latest.txt (version, tag, url, sha256, size, date, notes),
    4. tags the commit vX.Y and pushes the tag to origin (the private source repo),
    5. publishes the exe, the same exe as Harvesta-Setup-vX.Y.exe (the name makes it run as the
       setup wizard, app/src/install.rs) and harvesta-latest.txt as release vX.Y of
       nozinoz/harvesta-releases (public: the app reads releases/latest/download/harvesta-latest.txt),
    6. marks the CHANGELOG section released (tag, commit, date), commits and pushes it.
  The files are kept in runs\release-vX.Y.

  HV-120: one release line and one update feed. A version with an -rc.N suffix (0.5.0-rc.64) is a
  release candidate: it needs -PreRelease and goes up as a GitHub pre-release, never Latest, without
  harvesta-latest.txt, so no installed copy moves to it; its notes are the CHANGELOG section of the
  version it leads to. After each final release the script lists, as a dry run, the older releases
  the keep rule lets go (tools\release-keep.ps1). -Prune makes that list on its own; deleting them
  takes -Prune -Delete -Plan <the dry run's file>, run only after the user's OK, and is refused
  when the releases have changed since that list was made.

.EXAMPLE
  .\tools\release.ps1 -DryRun   # build and write the manifest only: no tag, no release
  .\tools\release.ps1
  .\tools\release.ps1 -AsioSdk C:\SDKs\asiosdk
  .\tools\release.ps1 -Exe runs\laptop\harvesta.exe   # publish an exe built with ASIO on the laptop
  .\tools\release.ps1 -PreRelease                    # a release candidate (version x.y.z-rc.N)
  .\tools\release.ps1 -Prune                         # dry run: which releases the keep rule lets go
  .\tools\release.ps1 -Prune -Delete -Plan runs\prune-plan.txt   # after the user's OK only
#>
param(
    [switch]$DryRun,
    # Folder holding the Steinberg ASIO SDK (passed to build-asio.ps1).
    [string]$AsioSdk = 'C:\SDK\ASIOSDK',
    # Use the exe already built (target\release) instead of building: only with -DryRun.
    [switch]$SkipBuild,
    # An exe already built with ASIO from this same commit (on the PC that has the SDK); the
    # script then only tags and publishes, e.g. from a PC where gh is logged in.
    [string]$Exe,
    [string]$ReleasesRepo = 'nozinoz/harvesta-releases',
    # HV-120: publish a release candidate (version x.y.z-rc.N) as a pre-release.
    [switch]$PreRelease,
    # HV-120: list the releases the keep rule lets go (a dry run, nothing is deleted)...
    [switch]$Prune,
    # ... and, after the user's OK, delete exactly those listed in -Plan.
    [switch]$Delete,
    [string]$Plan
)

$ErrorActionPreference = 'Stop'
$Repo = Split-Path $PSScriptRoot -Parent
$App = Join-Path $Repo 'app'
Set-Location $Repo

# Native tools write progress to stderr, which Windows PowerShell 5.1 turns into terminating
# errors under 'Stop': run them with 'Continue' and judge them by their exit code.
function Invoke-Native {
    $ErrorActionPreference = 'Continue'
    & $args[0] @($args | Select-Object -Skip 1) 2>&1 | ForEach-Object { "$_" }
    $global:LASTEXITCODE = $LASTEXITCODE
}
function Invoke-Git { Invoke-Native git.exe @args | Write-Host; if ($LASTEXITCODE -ne 0) { throw "git $args failed" } }

# ---- HV-120: the keep rule ------------------------------------------------------------------------
. (Join-Path $PSScriptRoot 'release-keep.ps1')
function Get-PrunePlan {
    $json = (Invoke-Native gh release list -R $ReleasesRepo --limit 1000 --json 'tagName,isPrerelease,isLatest,isDraft') -join "`n"
    if ($LASTEXITCODE -ne 0) { throw "gh release list failed: $json" }
    Get-HvKeepPlan ($json | ConvertFrom-Json)
}
function Show-PrunePlan($PlanRows, [string]$PlanFile) {
    foreach ($r in $PlanRows) { Write-Host ('  {0,-6} {1,-16} {2}' -f $(if ($r.Keep) { 'keep' } else { 'DELETE' }), $r.Tag, $r.Why) }
    # @(): an empty list stays a list (a function hands an empty array back as $null)
    $list = @(Format-HvDeleteList $PlanRows)
    New-Item -ItemType Directory -Force (Split-Path $PlanFile -Parent) | Out-Null
    [IO.File]::WriteAllLines($PlanFile, [string[]]$list)
    if ($list.Count -eq 0) { Write-Host 'Nothing to delete.' }
    else { Write-Host "Dry run: $($list.Count) release(s) would be deleted, listed in $PlanFile. Nothing is deleted without the user's OK; then: .\tools\release.ps1 -Prune -Delete -Plan $PlanFile" }
}
if ($Delete -and -not $Prune) { throw '-Delete goes with -Prune.' }
if ($Prune) {
    $rows = Get-PrunePlan
    if (-not $Delete) {
        Show-PrunePlan $rows (Join-Path $Repo 'runs\prune-plan.txt')
        return
    }
    if (-not $Plan -or -not (Test-Path $Plan)) { throw 'Refused: -Delete needs -Plan, the file the dry run wrote (run -Prune first and get the user''s OK).' }
    $approved = @(Get-Content $Plan | Where-Object { $_.Trim() })
    $now = @(Format-HvDeleteList $rows)
    if (($approved -join "`n") -ne ($now -join "`n")) {
        throw "Refused: the releases changed since the dry run. Approved: $($approved -join ', '). Now: $($now -join ', '). Run -Prune again and get a new OK."
    }
    foreach ($line in $approved) {
        $t = $line -replace '^delete ', ''
        if (($rows | Where-Object { $_.Tag -eq $t }).Keep) { throw "Refused: $t is one the keep rule keeps." }
        Write-Host "Deleting release $t from $ReleasesRepo..."
        # the release goes; its git tag stays in the releases repo (cheap, and the history stays readable)
        Invoke-Native gh release delete $t -R $ReleasesRepo --yes | Write-Host
        if ($LASTEXITCODE -ne 0) { throw "gh release delete $t failed." }
    }
    Write-Host "Deleted $($approved.Count) release(s)."
    return
}
if ($Delete -or $Plan) { throw '-Delete and -Plan go with -Prune.' }

# ---- version, tag and CHANGELOG section ----------------------------------------------------------
$cargo = Get-Content (Join-Path $App 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version\s*=\s*"((\d+\.\d+\.\d+)(-rc\.\d+)?)"') { throw 'No version in app/Cargo.toml.' }
$version = $Matches[1]
$base = $Matches[2]
$isRc = [bool]$Matches[3]
$short = $base -replace '\.0$', ''
# HV-120: a candidate is tagged with its full version (v0.5.0-rc.64) and takes its notes from the
# CHANGELOG section of the release it leads to; a final release is tagged v1.0, v1.0.1
$notesTag = "v$short"
$tag = if ($isRc) { "v$version" } else { $notesTag }
if ($isRc -and -not $PreRelease) { throw "Version $version is a release candidate: publish it with -PreRelease (never as Latest)." }
if ($PreRelease -and -not $isRc) { throw "-PreRelease is for versions x.y.z-rc.N; $version is a final release." }

$changelogPath = Join-Path $Repo 'CHANGELOG.md'
$lines = Get-Content $changelogPath -Encoding UTF8
$start = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
    # the section may be headed v1.0 or v1.0.0
    if ($lines[$i] -match "^## ($([regex]::Escape($notesTag))|v$([regex]::Escape($base)))(\s|$)") { $start = $i; break }
}
if ($start -lt 0) { throw "CHANGELOG.md has no '## $notesTag' section." }
$end = $lines.Count
for ($i = $start + 1; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match '^## ') { $end = $i; break }
}
$section = $lines[($start + 1)..($end - 1)]
# one note per bullet (continuation lines joined), without the Markdown bold, italic and code marks
$notes = @()
foreach ($l in $section) {
    if ($l -match '^- (.*)') { $notes += $Matches[1] }
    elseif ($l -match '^\s+(\S.*)' -and $notes.Count -gt 0) { $notes[-1] += ' ' + $Matches[1] }
}
$notes = $notes | ForEach-Object { ($_ -replace '\*', '' -replace '`', '').Trim() }
if ($notes.Count -eq 0) { throw "The CHANGELOG section $notesTag has no bullets." }

if (-not $DryRun) {
    if (git status --porcelain) { throw 'The working tree has changes: commit them first.' }
    if (git tag --list $tag) { throw "Tag $tag exists already: raise the version in app/Cargo.toml." }
    Invoke-Native gh release view $tag -R $ReleasesRepo | Out-Null
    if ($LASTEXITCODE -eq 0) { throw "$ReleasesRepo already has a release $tag." }
}
$commit = (git rev-parse --short HEAD).Trim()

# ---- build ---------------------------------------------------------------------------------------
if ($SkipBuild -and -not $DryRun) { throw '-SkipBuild is for dry runs: a release is always built with ASIO.' }
if ($Exe) {
    if (-not (Test-Path $Exe)) { throw "No exe at $Exe." }
    $built = (Resolve-Path $Exe).Path
} elseif (-not $SkipBuild) {
    Write-Host "Building Harvesta $tag ($commit) with ASIO..."
    Push-Location $App
    try {
        & (Join-Path $Repo 'tools\asio-probe\build-asio.ps1') -AsioSdk $AsioSdk build --release --features asio,stems
        if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
    } finally { Pop-Location }
}
if (-not $Exe) {
    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $App 'target' }
    $built = Join-Path $targetDir 'release\harvesta.exe'
}

$out = Join-Path $Repo "runs\release-$tag"
New-Item -ItemType Directory -Force $out | Out-Null
$exe = Join-Path $out 'harvesta.exe'
Copy-Item $built $exe -Force
# HV-117: the built exe says what it was compiled with (--build-info); a release without asio and stems is
# refused, naming what is missing (rc.53 to rc.55 went out without stems and nothing said so)
$info = (& $exe --build-info | Select-Object -First 1)
if (-not $info -or $info -notmatch 'version=') { throw "Refused: $exe did not answer --build-info (is it a build of this tree?)." }
$missing = @('asio', 'stems') | Where-Object { $info -notmatch "(^|\s)$_=on(\s|$)" }
if ($missing) { throw "Refused: the exe was built without: $($missing -join ', ') ($info). Build with --features asio,stems." }
Write-Host "Build info: $info"
# HV-151: a release is made from a clean tree, and the exe says the commit that gets the tag
if ($info -match '(^|\s)commit=([0-9a-f]{7,40})(\s|$)') { $exeCommit = $Matches[2] } else { throw "Refused: the exe does not say a git commit ($info): build it from this tree with this script's own build step." }
if ($info -match '(^|\s)dirty=yes(\s|$)') { throw "Refused: the exe was built from source changed since commit $exeCommit (dirty=yes): commit first, then build." }
$headCommit = (git rev-parse --short HEAD).Trim()
if (-not ($headCommit.StartsWith($exeCommit) -or $exeCommit.StartsWith($headCommit))) { throw "Refused: the exe was built from commit $exeCommit but HEAD is $headCommit, the commit that gets the tag." }
# HV-100: Smart App Control only lets a signed exe run. Off until HARVESTA_SIGN_MODE is set
# (tools\sign-exe.ps1). The exe is signed BEFORE its hash goes into the manifest: the updater checks
# the downloaded bytes against that hash and size.
& (Join-Path $PSScriptRoot 'sign-exe.ps1') $exe
$signed = (Get-AuthenticodeSignature $exe).SignerCertificate
if ($env:HARVESTA_SIGN_REQUIRED -eq '1' -and -not $signed) { throw 'Refused: HARVESTA_SIGN_REQUIRED=1 and the exe is not signed (set HARVESTA_SIGN_MODE, see tools\sign-exe.ps1).' }
if (-not $signed) { Write-Host 'NOTE: this exe is unsigned: Smart App Control will block it on a computer that has it on.' }
# the same bytes under the setup's name: people download and run this one to install
. (Join-Path $PSScriptRoot 'release-manifest.ps1')
$setup = Join-Path $out (Get-HvSetupName $tag)
Copy-Item $exe $setup -Force

# ---- manifest ------------------------------------------------------------------------------------
# single download: the manifest's url and sha256 describe the Setup file (the same bytes as the exe)
$sha = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
$size = (Get-Item $setup).Length
$date = (Get-Date).ToString('yyyy-MM-dd')
$manifest = New-HvManifestLines $version $tag $ReleasesRepo $setup $commit $date $notes
$manifestPath = Join-Path $out 'harvesta-latest.txt'
[IO.File]::WriteAllLines($manifestPath, $manifest)
$notesPath = Join-Path $out 'notes.md'
[IO.File]::WriteAllLines($notesPath, (New-HvReleaseNotes $tag $ReleasesRepo $section))
Write-Host "Built $setup ($([math]::Round($size / 1MB, 1)) MB, sha256 $sha)"

# ---- HV-081: the stems models never go public ----------------------------------------------------
# The HT-Demucs weights' licence is unclear: private use only (the user's OK, 9 Nov 2026). Nothing
# that is or holds them (an .onnx/.ort model, a Demucs .th checkpoint, onnxruntime.dll) may be
# among the files to upload or in the repository, and an exe big enough to embed one (a model is
# 170 MB) is refused. Harvesta runs without them; stems are then shown as unavailable.
# HV-084: the GPU runtimes (DirectML, OpenVINO and its TBB libraries) are private too, and so is
# the Visual C++ runtime copied next to them (HV-086).
$modelPattern = '\.(onnx|ort|th)$|onnxruntime.*\.dll$|(^|[\/])(directml|openvino|tbb|msvcp140|vcruntime140)[^\/]*\.dll$'
$inUpload = @(Get-ChildItem $out -Recurse -File | Where-Object { $_.Name -match $modelPattern })
if ($inUpload) { throw "Refused: stems model files in the release folder: $($inUpload.Name -join ', ')." }
$tracked = @(git ls-files | Where-Object { $_ -match $modelPattern })
if ($tracked) { throw "Refused: stems model files tracked by git: $($tracked -join ', ')." }
# The Steinberg ASIO SDK (C:\SDK\ASIOSDK) and the bindings made from it (asio_bindings.rs) are the
# user's under Steinberg's licence: used to build, never published or committed (12 Nov 2026).
$sdkPattern = '^asio_bindings\.rs$|^ASIO-SDK.*\.zip$|^asiosdk|^asio\.h$|^asiodrivers\.(h|cpp)$|^asiolist\.(h|cpp)$'
$sdkUpload = @(Get-ChildItem $out -Recurse -File | Where-Object { $_.Name -match $sdkPattern })
if ($sdkUpload) { throw "Refused: ASIO SDK files in the release folder: $($sdkUpload.Name -join ', ')." }
$sdkTracked = @(git ls-files | Where-Object { (Split-Path $_ -Leaf) -match $sdkPattern })
if ($sdkTracked) { throw "Refused: ASIO SDK files tracked by git: $($sdkTracked -join ', ')." }
if ($size -gt 100MB) { throw "Refused: the exe is $([math]::Round($size / 1MB)) MB, big enough to hold a stems model (the limit is 100 MB)." }

if ($DryRun) {
    Write-Host "Dry run: nothing tagged or published. Files in $out"
    return
}

# ---- tag and publish -----------------------------------------------------------------------------
Invoke-Git tag -a $tag -m "Harvesta $tag"
Invoke-Git push origin $tag
if ($isRc) {
    # HV-120: a candidate is a pre-release, never Latest, and carries no update file
    Invoke-Native gh release create $tag $setup -R $ReleasesRepo --title "Harvesta $version (release candidate)" --notes-file $notesPath --prerelease --latest=false | Write-Host
    if ($LASTEXITCODE -ne 0) { throw "gh release create failed (the tag $tag is pushed; rerun the release by hand)." }
    Write-Host "Published release candidate ${tag} as a pre-release: https://github.com/$ReleasesRepo/releases/tag/$tag"
    return
}
Invoke-Native gh release create $tag $setup $manifestPath -R $ReleasesRepo --title "Harvesta $tag" --notes-file $notesPath --latest | Write-Host
if ($LASTEXITCODE -ne 0) { throw "gh release create failed (the tag $tag is pushed; rerun the release by hand)." }

# ---- CHANGELOG: the section is released ----------------------------------------------------------
$lines[$start] = "## $tag (tag ``$tag``, commit $commit, $date)"
# the repository keeps LF line ends
[IO.File]::WriteAllText($changelogPath, (($lines -join "`n") + "`n"))
Invoke-Git add CHANGELOG.md
Invoke-Git commit -m "CHANGELOG: $tag released ($commit)"
Invoke-Git push origin HEAD
Write-Host "Released Harvesta ${tag}: https://github.com/$ReleasesRepo/releases/tag/$tag"
# HV-120: what the keep rule now lets go: listed only, deleted after the user's OK (-Prune -Delete)
Write-Host 'Releases the keep rule now lets go (dry run):'
Show-PrunePlan (Get-PrunePlan) (Join-Path $Repo 'runs\prune-plan.txt')
