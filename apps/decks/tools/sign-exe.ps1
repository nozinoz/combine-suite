<#
.SYNOPSIS
  HV-100: sign Harvesta's own binaries so Smart App Control lets them run. OFF until the
  environment variable HARVESTA_SIGN_MODE is set; nothing here is needed for a normal build.

.DESCRIPTION
  What there is to sign: only harvesta.exe. The same file is the app, the setup wizard
  (Harvesta-Setup-vX.Y.exe is a copy under another name; the 1.0.x name the earlier Setup name still works), the uninstaller and the stems
  separation child (--separate, --separate-live). Every DLL it loads from the data folder
  (onnxruntime, OpenVINO, TBB, the Visual C++ runtime) is signed by its vendor already.
  Sign the exe BEFORE its SHA-256 goes into harvesta-latest.txt: the updater checks the
  downloaded bytes' hash and size against that manifest (update.rs), so the manifest must
  describe the signed file. release.ps1 does it in that order.

  HARVESTA_SIGN_MODE   store | pfx | azure   (unset, "" or "off": do nothing)
    store  a certificate already in Windows' certificate store: HARVESTA_SIGN_THUMBPRINT is its
           SHA-1 thumbprint. This is also the mode for a hardware token (the token shows its
           certificate there; its own PIN prompt appears) and for a .pfx imported once with
           Import-PfxCertificate. Looked up in CurrentUser\My, then LocalMachine\My.
    pfx    a .pfx file: HARVESTA_SIGN_PFX is its path, and its password is in the environment
           variable HARVESTA_SIGN_PFX_PASSWORD (never in a file, never printed). Prefer `store`:
           signtool's /p puts a password on its command line.
    azure  Azure Trusted Signing through signtool: HARVESTA_SIGN_AZURE_DLIB is the path of
           Azure.CodeSigning.Dlib.dll, HARVESTA_SIGN_AZURE_METADATA the path of its metadata
           .json (endpoint, account, profile); the sign-in is the user's own (az login or the
           AZURE_* variables). Needs signtool from the Windows SDK.
  HARVESTA_SIGN_TIMESTAMP     an RFC 3161 server URL (default: Microsoft's for azure, else
                              DigiCert's). Two more servers are tried when it does not answer.
  HARVESTA_SIGNTOOL           the path of signtool.exe (else PATH, else the newest Windows SDK's).
                              Without signtool, `store` and `pfx` use PowerShell's own signer.
  HARVESTA_SIGN_REQUIRED=1    a release stops when signing is off (release.ps1).
  HARVESTA_SIGN_ALLOW_UNTRUSTED=1  tests only, with a self-signed certificate: the signature
                              need not chain to a trusted root, and a timestamp may be left out
                              (HARVESTA_SIGN_TIMESTAMP=none).

  The certificate, its password and the Azure sign-in are the user's: never committed, never
  printed (output is scrubbed of the password), never written to a log.

.EXAMPLE
  $env:HARVESTA_SIGN_MODE = 'store'; $env:HARVESTA_SIGN_THUMBPRINT = '<thumbprint>'
  .\tools\sign-exe.ps1 app\target-asio\release\harvesta.exe
#>
[CmdletBinding()]
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Path)

$ErrorActionPreference = 'Stop'
$mode = ("$env:HARVESTA_SIGN_MODE").Trim().ToLowerInvariant()
if (-not $mode -or $mode -eq 'off') {
    Write-Host 'Signing is off (HARVESTA_SIGN_MODE is not set): the files stay unsigned.'
    return
}
if ($mode -notin 'store', 'pfx', 'azure') { throw "HARVESTA_SIGN_MODE is store, pfx or azure, not '$mode'." }
$untrustedOk = $env:HARVESTA_SIGN_ALLOW_UNTRUSTED -eq '1'

function Find-SignTool {
    if ($env:HARVESTA_SIGNTOOL) {
        if (-not (Test-Path $env:HARVESTA_SIGNTOOL)) { throw "HARVESTA_SIGNTOOL is not there: $env:HARVESTA_SIGNTOOL" }
        return $env:HARVESTA_SIGNTOOL
    }
    $c = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($c) { return $c.Source }
    foreach ($root in @("${env:ProgramFiles(x86)}\Windows Kits\10\bin", "$env:ProgramFiles\Windows Kits\10\bin")) {
        if (Test-Path $root) {
            $f = Get-ChildItem $root -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1
            if ($f) { return $f.FullName }
        }
    }
    return $null
}

# the timestamp servers to try, in order ('none' only for tests with a self-signed certificate)
$stamps = @()
if ($env:HARVESTA_SIGN_TIMESTAMP -eq 'none') {
    if (-not $untrustedOk) { throw "HARVESTA_SIGN_TIMESTAMP=none is for tests (HARVESTA_SIGN_ALLOW_UNTRUSTED=1): a release signature needs a timestamp." }
} else {
    $first = if ($env:HARVESTA_SIGN_TIMESTAMP) { $env:HARVESTA_SIGN_TIMESTAMP } elseif ($mode -eq 'azure') { 'http://timestamp.acs.microsoft.com' } else { 'http://timestamp.digicert.com' }
    $stamps = @($first, 'http://timestamp.sectigo.com', 'http://timestamp.globalsign.com/tsa/r6advanced1') | Select-Object -Unique
}

$signtool = Find-SignTool
if ($mode -eq 'azure') {
    if (-not $signtool) { throw 'Azure Trusted Signing needs signtool.exe (Windows SDK); set HARVESTA_SIGNTOOL.' }
    foreach ($v in 'HARVESTA_SIGN_AZURE_DLIB', 'HARVESTA_SIGN_AZURE_METADATA') {
        $p = [Environment]::GetEnvironmentVariable($v)
        if (-not $p -or -not (Test-Path $p)) { throw "$v must name an existing file." }
    }
}

# the secret, if any: scrubbed from everything this script prints
$secret = if ($mode -eq 'pfx') { $env:HARVESTA_SIGN_PFX_PASSWORD } else { $null }
function Scrub([string]$text) { if ($secret) { $text.Replace($secret, '********') } else { $text } }

$cert = $null
if ($mode -ne 'azure') {
    if ($mode -eq 'store') {
        $thumb = ("$env:HARVESTA_SIGN_THUMBPRINT" -replace '\s', '').ToUpperInvariant()
        if (-not $thumb) { throw 'HARVESTA_SIGN_THUMBPRINT is not set.' }
        $cert = foreach ($loc in 'Cert:\CurrentUser\My', 'Cert:\LocalMachine\My') {
            $m = Get-ChildItem $loc -ErrorAction SilentlyContinue | Where-Object { $_.Thumbprint -eq $thumb -and $_.HasPrivateKey }
            if ($m) { $m | Select-Object -First 1; break }
        }
        if (-not $cert) { throw "No certificate with a private key and thumbprint $thumb in the certificate store." }
    } else {
        $pfx = $env:HARVESTA_SIGN_PFX
        if (-not $pfx -or -not (Test-Path $pfx)) { throw 'HARVESTA_SIGN_PFX must name an existing .pfx file.' }
        if (-not $secret) { throw 'HARVESTA_SIGN_PFX_PASSWORD is not set.' }
        $sec = ConvertTo-SecureString $secret -AsPlainText -Force
        $cert = New-Object Security.Cryptography.X509Certificates.X509Certificate2($pfx, $sec)
    }
    if ($cert.NotAfter -lt (Get-Date)) { throw "The certificate expired on $($cert.NotAfter.ToString('yyyy-MM-dd'))." }
    # a code-signing certificate says so
    $eku = @($cert.Extensions | Where-Object { $_ -is [Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension] } | ForEach-Object { $_.EnhancedKeyUsages.Value })
    if ($eku.Count -gt 0 -and $eku -notcontains '1.3.6.1.5.5.7.3.3') { throw 'This certificate is not for code signing.' }
}

function Sign-One([string]$file) {
    $done = $false
    $tries = if ($stamps.Count) { $stamps } else { @('') }  # '' = no timestamp (tests only)
    foreach ($ts in $tries) {
        if ($signtool) {
            $sa = @('sign', '/fd', 'SHA256')
            if ($ts) { $sa += @('/tr', $ts, '/td', 'SHA256') }
            switch ($mode) {
                'store' { $sa += @('/sha1', $cert.Thumbprint); if ((Get-ChildItem 'Cert:\CurrentUser\My' | Where-Object Thumbprint -eq $cert.Thumbprint).Count -eq 0) { $sa += '/sm' } }
                'pfx'   { $sa += @('/f', $pfx, '/p', $secret) }
                'azure' { $sa += @('/dlib', $env:HARVESTA_SIGN_AZURE_DLIB, '/dmdf', $env:HARVESTA_SIGN_AZURE_METADATA) }
            }
            $sa += $file
            $out = & $signtool @sa 2>&1 | ForEach-Object { Scrub "$_" }
            if ($LASTEXITCODE -eq 0) { $done = $true; break }
            Write-Host (($out | Select-Object -Last 3) -join "`n")
        } else {
            $p = @{ FilePath = $file; Certificate = $cert; HashAlgorithm = 'SHA256' }
            if ($ts) { $p.TimestampServer = $ts }
            $r = Set-AuthenticodeSignature @p
            if ($r.SignerCertificate) { $done = $true; break }
            Write-Host "Set-AuthenticodeSignature: $($r.Status) $($r.StatusMessage)"
        }
        if ($ts) { Write-Host "Timestamp server $ts did not take it; trying the next." }
    }
    if (-not $done) { throw "Could not sign $file." }
    # checked, never assumed
    $s = Get-AuthenticodeSignature $file
    if (-not $s.SignerCertificate) { throw "$file has no signature after signing." }
    if ($s.Status -ne 'Valid' -and -not ($untrustedOk -and $s.Status -in 'UnknownError', 'NotTrusted')) {
        throw "$file is signed but Windows says $($s.Status): $($s.StatusMessage)"
    }
    if ($stamps.Count -and -not $s.TimeStamperCertificate) { throw "$file has no timestamp: the signature would end with the certificate." }
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
    Write-Host ("Signed {0}: {1}, {2}, sha256 {3}" -f $file, $s.SignerCertificate.Subject.Split(',')[0], $s.Status, $hash)
}

foreach ($f in $Path) {
    if (-not (Test-Path $f)) { throw "No file at $f." }
    Sign-One (Resolve-Path $f).Path
}
