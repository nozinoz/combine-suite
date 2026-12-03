<#
.SYNOPSIS
  Set up the environment for building cpal's ASIO backend with the windows-gnu toolchain, then
  run cargo in the current folder (for example tools\asio-probe or app).

.EXAMPLE
  cd tools\asio-probe; ..\asio-probe\build-asio.ps1 build --release
  cd tools\asio-probe; .\build-asio.ps1 run --release -- --json asio.json
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    # Folder holding the Steinberg ASIO SDK (common\, host\, host\pc\).
    [string]$AsioSdk = 'C:\SDK\ASIOSDK',
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$CargoArgs = @('build', '--release')
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path (Join-Path $AsioSdk 'common\asio.h'))) {
    # Never leave CPAL_ASIO_DIR unset: asio-sys would then download the SDK itself,
    # bypassing the licence acceptance.
    throw "ASIO SDK not found at $AsioSdk (expected common\asio.h)."
}

$winlibs = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter 'BrechtSanders.WinLibs*' |
    Select-Object -First 1
if (-not $winlibs) { throw 'WinLibs MinGW not found (winget install BrechtSanders.WinLibs.POSIX.MSVCRT).' }
$mingw = Join-Path $winlibs.FullName 'mingw64'
$llvm = 'C:\Program Files\LLVM'
# Without LLVM (the mini PC since 12 Nov 2026), asio-sys takes the bindings bindgen made from
# the same SDK on the Carbon: asio_bindings.rs next to the SDK, outside the repo (SDK-derived).
$prebuilt = Join-Path (Split-Path $AsioSdk -Parent) 'asio_bindings.rs'
$useLlvm = Test-Path (Join-Path $llvm 'lib\clang')
if (-not $useLlvm -and -not (Test-Path $prebuilt)) { throw "Neither LLVM ($llvm) nor $prebuilt is here: one is needed for the ASIO bindings." }

# WinLibs first, so its g++ and dlltool win over anything else on PATH.
$env:Path = "$mingw\bin;" + [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
    [Environment]::GetEnvironmentVariable('Path', 'User')
$env:CPAL_ASIO_DIR = $AsioSdk
if ($useLlvm) {
    $clangInc = (Get-ChildItem (Join-Path $llvm 'lib\clang') -Directory | Select-Object -First 1).FullName + '\include'
    $env:LIBCLANG_PATH = Join-Path $llvm 'bin'
    # bindgen's libclang needs its own builtin headers (x86intrin.h) and MinGW's Windows headers.
    $env:BINDGEN_EXTRA_CLANG_ARGS = "--target=x86_64-pc-windows-gnu -I`"$clangInc`" -I`"$mingw\x86_64-w64-mingw32\include`""
} else {
    $env:ASIO_SYS_BINDINGS = $prebuilt
}

& cargo @CargoArgs
$code = $LASTEXITCODE
# HV-100: a release build of the app is signed when HARVESTA_SIGN_MODE is set (off by default)
if ($code -eq 0 -and $env:HARVESTA_SIGN_MODE -and ($CargoArgs -contains 'build') -and ($CargoArgs -contains '--release')) {
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $built = Join-Path $target 'release\harvesta.exe'
    if (Test-Path $built) { & (Join-Path $PSScriptRoot '..\sign-exe.ps1') $built }
}
# Guard: asio-sys must never have downloaded the SDK by itself (it unpacks into the temp folder).
$stray = @('asio_sdk', 'asio_sdk.zip') | ForEach-Object { Join-Path ([IO.Path]::GetTempPath()) $_ } | Where-Object { Test-Path $_ }
if ($stray) {
    Write-Error ("An ASIO SDK copy is in the temp folder (asio-sys downloaded it): " + ($stray -join ', ') + ". Delete it, and build only through this script.")
    exit 3
}
exit $code
