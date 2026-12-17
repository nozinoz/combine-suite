<#
.SYNOPSIS
    Repeatable SemVer package & release helper for Combine Suite components.
.DESCRIPTION
    Publishes a versioned component artifact to nozinoz/combine-suite-releases
    under tag `<Component>-v<Version>` with `SHA-256: <hash>` in the release body
    so Combine Package Manager can automatically discover and verify updates.
    Never overwrites an already-published tag.
#>
param(
    [Parameter(Mandatory)][ValidateSet("decks", "crate", "package-manager", "console", "link", "kit", "trellis", "assist", "synth")]
    [string]$Component,
    [Parameter(Mandatory)]
    [string]$Version,
    [string]$SigningKey = $env:COMBINE_SIGNING_KEY,
    [string]$ManifestPath = "",
    [Parameter(Mandatory)]
    [string]$ArtifactPath,
    [string]$Notes = "",
    [string]$ReleasesRepo = "nozinoz/combine-suite-releases",
    [switch]$SkipUxGate
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path $ArtifactPath)) { throw "Artifact not found: $ArtifactPath" }

if (-not $SkipUxGate) {
    $harness = Join-Path $PSScriptRoot "ui-ux-harness.ps1"
    if (Test-Path $harness) {
        Write-Host "Running Layer 3 Pre-Publish UI/UX Gate for $Component..."
        powershell -NoProfile -File $harness -Component $Component
        if ($LASTEXITCODE -ne 0) {
            throw "Refused: Layer 3 UI/UX gate failed for $Component (use -SkipUxGate to override)."
        }
    }
}

$tag = "$Component-v$Version"
$prevPref = $ErrorActionPreference
$ErrorActionPreference = "Continue"
gh release view $tag --repo $ReleasesRepo 2>$null 1>$null
$exists = ($LASTEXITCODE -eq 0)
$ErrorActionPreference = $prevPref
if ($exists) {
    throw "Refused: $ReleasesRepo already has release $tag. Bump the version instead of overwriting."
}

$sha = (Get-FileHash $ArtifactPath -Algorithm SHA256).Hash.ToUpperInvariant()
$body = if ($Notes) { "$Notes`n`nSHA-256: $sha" } else { "$Component v$Version`n`nSHA-256: $sha" }

if ($SigningKey -and $ManifestPath) {
    $pkgExe = Join-Path (Split-Path -Parent $PSScriptRoot) "target\release\combine-package-manager.exe"
    if (-not (Test-Path $pkgExe)) {
        throw "Refused: $pkgExe not found to sign manifest $ManifestPath"
    }
    Write-Host "Signing manifest $ManifestPath with Ed25519..."
    $signProc = Start-Process -FilePath $pkgExe -ArgumentList @("--sign-manifest", $ManifestPath, "--key", $SigningKey) -Wait -PassThru -NoNewWindow
    if ($signProc.ExitCode -ne 0) {
        throw "Refused: Ed25519 manifest signing failed with exit $($signProc.ExitCode)"
    }
}

Write-Host "Publishing $tag ($sha) to $ReleasesRepo..."
gh release create $tag $ArtifactPath --repo $ReleasesRepo --title "$($Component.ToUpper()) v$Version" --notes $body
