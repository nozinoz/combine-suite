<#
.SYNOPSIS
    Exports, Ed25519-signs, verifies, and publishes `suite-manifest.json` to `nozinoz/combine-suite-releases`.
#>
param(
    [string]$SigningKey = "$env:LOCALAPPDATA\Combine\keys\combine-release.key",
    [string]$ManifestOut = "$env:TEMP\suite-manifest.json",
    [string]$ReleasesRepo = "nozinoz/combine-suite-releases"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$PkgExe = Join-Path $RepoRoot "target\release\combine-package-manager.exe"
if (-not (Test-Path $PkgExe)) { throw "Missing $PkgExe" }
if (-not (Test-Path $SigningKey)) { throw "Missing Ed25519 signing key: $SigningKey" }

Write-Host "Exporting suite manifest from $ReleasesRepo..."
& $PkgExe --export-manifest $ManifestOut
if ($LASTEXITCODE -ne 0) { throw "--export-manifest failed with exit $LASTEXITCODE" }

Write-Host "Signing $ManifestOut with $SigningKey..."
& $PkgExe --sign-manifest $ManifestOut --key $SigningKey
if ($LASTEXITCODE -ne 0) { throw "--sign-manifest failed with exit $LASTEXITCODE" }

Write-Host "Verifying signed manifest against embedded public key..."
& $PkgExe --verify-manifest $ManifestOut
if ($LASTEXITCODE -ne 0) { throw "--verify-manifest failed with exit $LASTEXITCODE" }

$tag = "suite-manifest-latest"
$prevPref = $ErrorActionPreference
$ErrorActionPreference = "Continue"
gh release view $tag --repo $ReleasesRepo 2>$null 1>$null
$exists = ($LASTEXITCODE -eq 0)
$ErrorActionPreference = $prevPref

if ($exists) {
    gh release upload $tag $ManifestOut --repo $ReleasesRepo --clobber
} else {
    gh release create $tag $ManifestOut --repo $ReleasesRepo --title "Combine Suite Signed Manifest" --notes "Ed25519-signed suite-manifest.json for combine-package-manager"
}
if ($LASTEXITCODE -ne 0) { throw "Failed publishing $tag to $ReleasesRepo" }
Write-Host "Published signed suite-manifest.json cleanly under $tag."
