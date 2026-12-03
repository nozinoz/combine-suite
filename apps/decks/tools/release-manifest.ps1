<#
.SYNOPSIS
  Single-download release page: the manifest (harvesta-latest.txt) and the release notes' first lines.
  Dot-sourced by release.ps1 and release-manifest.tests.ps1.

.DESCRIPTION
  One download: Harvesta-Setup-<tag>.exe. The exe and the Setup are the same bytes (the Setup is the exe under a
  name that makes it run as the setup wizard), so the manifest's url and sha256 describe the Setup file, and the
  updater (which reads url and sha256 and stages harvesta-<ver>.exe itself) gets the same bytes.
#>

function Get-HvSetupName([string]$Tag) { "Harvesta-Setup-$Tag.exe" }

# The manifest lines. $SetupPath is the file that is uploaded: its sha256 and size are what the manifest holds.
function New-HvManifestLines([string]$Version, [string]$Tag, [string]$ReleasesRepo, [string]$SetupPath, [string]$Commit, [string]$Date, [string[]]$Notes) {
    $sha = (Get-FileHash $SetupPath -Algorithm SHA256).Hash.ToLower()
    $size = (Get-Item $SetupPath).Length
    @(
        "version=$Version"
        "tag=$Tag"
        "url=https://github.com/$ReleasesRepo/releases/download/$Tag/$(Get-HvSetupName $Tag)"
        "sha256=$sha"
        "size=$size"
        "date=$Date"
        "commit=$Commit"
    ) + ($Notes | ForEach-Object { "notes=$_" })
}

# The release notes start with the download link and a line about the .txt, then the CHANGELOG section.
function New-HvReleaseNotes([string]$Tag, [string]$ReleasesRepo, [string[]]$Section) {
    @(
        "**[Download Harvesta](https://github.com/$ReleasesRepo/releases/download/$Tag/$(Get-HvSetupName $Tag))**"
        ''
        'harvesta-latest.txt is for automatic updates: the app reads it; you do not need to download it.'
        ''
    ) + $Section
}
