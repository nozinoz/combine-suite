param(
    [string]$YogaHost = "nozzi@192.168.0.218",
    [string]$RemoteDir = "C:\Combine-100k-Bench"
)
$ErrorActionPreference = "Stop"

# Build release test binary locally via mandatory build-slot wrapper
$env:PATH = "C:\Users\nosta\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.MSVCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin;$env:PATH"
powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "yoga-100k-testbin" -Run "cargo test --release -p crate --no-run"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$testExe = Get-ChildItem "c:\DEV\COMBINE\target\release\deps\crate-*.exe" |
    Where-Object { $_.Name -notmatch '\.d$' } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $testExe) { throw "Could not find compiled crate test binary under target/release/deps" }

$mingw = "C:\Program Files\Git\mingw64\bin"
$dlls = @("libstdc++-6.dll", "libgcc_s_seh-1.dll", "libwinpthread-1.dll")

ssh $YogaHost "powershell -NoProfile -Command `"New-Item -ItemType Directory -Force -Path '$RemoteDir' | Out-Null`""
scp $testExe.FullName "${YogaHost}:$RemoteDir\crate-tests.exe"
foreach ($d in $dlls) {
    scp (Join-Path $mingw $d) "${YogaHost}:$RemoteDir\$d"
}

Write-Host "Running CRATE_MEASURE_100K=1 on $YogaHost..."
ssh $YogaHost "powershell -NoProfile -Command `"`$env:PATH='$RemoteDir;' + `$env:PATH; `$env:CRATE_MEASURE_100K='1'; & '$RemoteDir\crate-tests.exe' measure_the_100k_import --nocapture`""
