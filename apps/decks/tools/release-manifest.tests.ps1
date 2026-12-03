# Single-download release page: the manifest describes the Setup file. Run: powershell -File tools\release-manifest.tests.ps1
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-manifest.ps1')
$script:n = 0
$script:n = 0
function Check($cond, $what) { $script:n++; if (-not $cond) { throw "FAILED: $what" } }
$d = Join-Path ([IO.Path]::GetTempPath()) "hv-manifest-test-$PID"
New-Item -ItemType Directory -Force $d | Out-Null
try {
    $exe = Join-Path $d 'harvesta.exe'
    [IO.File]::WriteAllBytes($exe, [byte[]](1..200 | ForEach-Object { $_ % 251 }))
    $setup = Join-Path $d (Get-HvSetupName 'v1.2')
    Copy-Item $exe $setup
    Check ((Split-Path $setup -Leaf) -eq 'Harvesta-Setup-v1.2.exe') 'the Setup name'
    $m = New-HvManifestLines '1.2.0' 'v1.2' 'nozinoz/harvesta-releases' $setup 'abc1234' '2026-11-22' @('one', 'two')
    $kv = @{}; foreach ($l in $m) { if ($l -match '^([a-z0-9]+)=(.*)$') { if (-not $kv.ContainsKey($Matches[1])) { $kv[$Matches[1]] = $Matches[2] } } }
    Check ($kv.url -eq 'https://github.com/nozinoz/harvesta-releases/releases/download/v1.2/Harvesta-Setup-v1.2.exe') "url is the Setup: $($kv.url)"
    Check ($kv.url -notmatch 'harvesta\.exe') 'no separate exe asset in the url'
    Check ($kv.sha256 -eq (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()) 'sha256 is the Setup file hash'
    Check ($kv.sha256 -eq (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()) 'and the exe hash: the same bytes'
    Check ([int]$kv.size -eq (Get-Item $setup).Length) 'size is the Setup size'
    Check (($m | Where-Object { $_ -like 'notes=*' }).Count -eq 2) 'the notes lines stay'
    $notes = New-HvReleaseNotes 'v1.2' 'nozinoz/harvesta-releases' @('- a fix')
    Check ($notes[0] -like '**[Download Harvesta]*Harvesta-Setup-v1.2.exe*') 'the notes start with the Download Harvesta link'
    Check (($notes[2] -match 'harvesta-latest\.txt' -and $notes[2] -match 'automatic updates')) 'the .txt line'
    Check ($notes -contains '- a fix') 'the changelog section follows'
} finally { Remove-Item $d -Recurse -Force -ErrorAction SilentlyContinue }
Write-Host "ok: $script:n checks"
