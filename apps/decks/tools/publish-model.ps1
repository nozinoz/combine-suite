<#
.SYNOPSIS
  Publish the stems model set as its own release assets (HV-121), so Harvesta can fetch it by itself.

.DESCRIPTION
  Harvesta (app/src/model_dl.rs) reads `harvesta-model.txt` from the release tagged `models` of the public
  repo and downloads the files it lists into %APPDATA%\Harvesta\models, checking each file's size and
  SHA-256. A file that already matches is never downloaded again.

  This script, run on the machine that has the models (the mini PC):
    1. takes the model set from the data folder's models folder: htdemucs.onnx, onnxruntime.dll, every
       .dll in openvino\ and the Visual C++ runtime files (msvcp140*, vcruntime140*), plus
       htdemucs_ft-3.onnx with -IncludeVocalModel,
    2. writes harvesta-model.txt (path|sha256|size|asset name) and copies the files to runs\model\assets
       under their asset names (a folder separator becomes "__"),
    3. with -Publish only: creates the release `models` if it is not there (a PRE-release, so GitHub's
       "latest" release, which the app's updater follows, is never this one) and uploads the assets,
       replacing files of the same name.

  Nothing is published without -Publish. The model weights are never committed (tools/stems/README.md) and
  tools\release.ps1 still refuses them in the exe's release folder: this script uses its own folder,
  runs\model, which is not tracked.

.EXAMPLE
  .\tools\publish-model.ps1                    # build the manifest and the asset folder, publish nothing
  .\tools\publish-model.ps1 -Publish           # after the user's OK
#>
param(
    [string]$ModelsDir = (Join-Path $env:APPDATA 'Harvesta\models'),
    [string]$ReleasesRepo = 'nozinoz/harvesta-releases',
    [string]$Tag = 'models',
    [switch]$IncludeVocalModel,
    [switch]$Publish
)

$ErrorActionPreference = 'Stop'
$Repo = Split-Path $PSScriptRoot -Parent

# Native tools write progress and errors to stderr, which Windows PowerShell 5.1 turns into terminating errors under 'Stop' (gh's "release not
# found" died here exactly when the release had to be created): run them with 'Continue' and judge them by their exit code. As in release.ps1.
function Invoke-Native {
    $ErrorActionPreference = 'Continue'
    & $args[0] @($args | Select-Object -Skip 1) 2>&1 | ForEach-Object { "$_" }
    $global:LASTEXITCODE = $LASTEXITCODE
}

if (-not (Test-Path $ModelsDir)) { throw "No models folder at $ModelsDir." }
$ModelsDir = (Resolve-Path $ModelsDir).Path

function Test-Wanted([string]$rel) {
    $l = $rel.ToLowerInvariant()
    if ($l -eq 'htdemucs.onnx' -or $l -eq 'onnxruntime.dll') { return $true }
    if ($IncludeVocalModel -and $l -eq 'htdemucs_ft-3.onnx') { return $true }
    if ($l -match '^openvino/[^/]+\.dll$') { return $true }
    if ($l -match '^(msvcp140|vcruntime140)[^/]*\.dll$') { return $true }
    return $false
}

$files = @()
Get-ChildItem $ModelsDir -Recurse -File | ForEach-Object {
    $rel = $_.FullName.Substring($ModelsDir.Length).TrimStart('\', '/').Replace('\', '/')
    if (Test-Wanted $rel) { $files += [pscustomobject]@{ Rel = $rel; Path = $_.FullName; Size = $_.Length } }
}
foreach ($need in 'htdemucs.onnx', 'onnxruntime.dll') {
    if (-not ($files | Where-Object { $_.Rel -eq $need })) { throw "$need is not in $ModelsDir." }
}

$out = Join-Path $Repo 'runs\model'
$assets = Join-Path $out 'assets'
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $assets | Out-Null

$lines = @("models=$((Get-Date).ToString('yyyyMMdd'))")
foreach ($f in ($files | Sort-Object Rel)) {
    $asset = $f.Rel.Replace('/', '__')
    $sha = (Get-FileHash $f.Path -Algorithm SHA256).Hash.ToLower()
    Copy-Item $f.Path (Join-Path $assets $asset)
    $lines += "file=$($f.Rel)|$sha|$($f.Size)|$asset"
    Write-Host ("{0,-40} {1,10:N1} MB  {2}" -f $f.Rel, ($f.Size / 1MB), $sha.Substring(0, 12))
}
$manifest = Join-Path $assets 'harvesta-model.txt'
[IO.File]::WriteAllLines($manifest, $lines)
$total = ($files | Measure-Object Size -Sum).Sum
Write-Host "Model set: $($files.Count) files, $([math]::Round($total / 1MB)) MB. Manifest and assets are in $assets"

if (-not $Publish) {
    Write-Host 'Nothing published (add -Publish after the user''s OK).'
    return
}

Invoke-Native gh release view $Tag -R $ReleasesRepo | Out-Null
if ($LASTEXITCODE -ne 0) {
    # a pre-release: GitHub's "latest" (what the updater follows) must stay the newest Harvesta release
    Invoke-Native gh release create $Tag -R $ReleasesRepo --title 'Stem model' --prerelease --notes 'The stems model set for Harvesta (downloaded by the app itself; checked against the list in harvesta-model.txt).' | Write-Host
    if ($LASTEXITCODE -ne 0) { throw 'gh release create failed.' }
}
$upload = @(Get-ChildItem $assets -File | ForEach-Object { $_.FullName })
Invoke-Native gh release upload $Tag @upload -R $ReleasesRepo --clobber | Write-Host
if ($LASTEXITCODE -ne 0) { throw 'gh release upload failed.' }
Write-Host "Published the model set to https://github.com/$ReleasesRepo/releases/tag/$Tag"
