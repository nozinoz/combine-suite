param(
    [string]$YogaHost = "nozzi@192.168.0.218",
    [string]$RemoteDir = "C:\Combine-100k-Bench",
    [int]$SshTimeoutSec = 10
)
$ErrorActionPreference = "Stop"

# Build release test binary locally via mandatory build-slot wrapper
$winlibs = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter 'BrechtSanders.WinLibs*' -ErrorAction SilentlyContinue |
    Select-Object -First 1
$mingw = if ($winlibs -and (Test-Path (Join-Path $winlibs.FullName 'mingw64\bin'))) {
    Join-Path $winlibs.FullName 'mingw64\bin'
} else {
    "C:\Program Files\Git\mingw64\bin"
}
if (Test-Path $mingw) {
    $env:PATH = "$mingw;$env:PATH"
}

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $repoRoot
try {
    powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "yoga-100k-testbin" -Run "cargo test --release -p crate --offline --no-run"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

$testExe = Get-ChildItem (Join-Path $repoRoot "target\release\deps\crate-*.exe") |
    Where-Object { $_.Name -notmatch '\.d$' } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $testExe) { throw "Could not find compiled crate test binary under target/release/deps" }

$dlls = @("libstdc++-6.dll", "libgcc_s_seh-1.dll", "libwinpthread-1.dll")
$sshOpts = @("-n", "-o", "BatchMode=yes", "-o", "ConnectTimeout=$SshTimeoutSec")
$scpOpts = @("-o", "BatchMode=yes", "-o", "ConnectTimeout=$SshTimeoutSec")

$mkCmd = "New-Item -ItemType Directory -Force -Path '$RemoteDir' | Out-Null"
$mkEnc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($mkCmd))
& ssh @sshOpts $YogaHost "powershell -NoProfile -EncodedCommand $mkEnc"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

& scp @scpOpts $testExe.FullName "${YogaHost}:$RemoteDir\crate-tests.exe"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

foreach ($d in $dlls) {
    $dllPath = Join-Path $mingw $d
    if (Test-Path $dllPath) {
        & scp @scpOpts $dllPath "${YogaHost}:$RemoteDir\$d"
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
}

Write-Host "Running CRATE_MEASURE_100K=1 on $YogaHost..."
$runCmd = @"
`$env:CRATE_MEASURE_100K = '1'
`$env:PATH = '$RemoteDir;' + `$env:PATH
& '$RemoteDir\crate-tests.exe' measure_the_100k_import --nocapture 2>&1 | ForEach-Object { "`$_" }
exit `$LASTEXITCODE
"@
$runEnc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($runCmd))
& ssh @sshOpts $YogaHost "powershell -NoProfile -EncodedCommand $runEnc"
exit $LASTEXITCODE
