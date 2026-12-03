# lenovo-plan.ps1 (25 Nov): READ-ONLY inventory of Lenovo-published software for a removal plan. Removes, stops and changes NOTHING. One process.
# Output CSV columns: section, kind, name, version, publisher, how_removed, owner_or_path, depends_or_note
param([string]$Out = 'C:\HvTest\lean\yoga-lenovo-uninstall-plan.csv')
$ErrorActionPreference = 'SilentlyContinue'
$rows = New-Object System.Collections.Generic.List[object]
function Add($section, $kind, $name, $ver, $pub, $how, $owner, $note) { $rows.Add([pscustomobject]@{ section = $section; kind = $kind; name = $name; version = $ver; publisher = $pub; how_removed = $how; owner_or_path = $owner; depends_or_note = $note }) }
$rx = 'Lenovo|Vantage|E046963F|ThinkPad|Smart ?Standby|SmartSense|Smart ?Performance|Service ?Bridge|TVT|TVSU|IBMPM|LITS|Intelligent Thermal|Power Manager|Hotkey|TPHK|Dolby|Synaptics|Wacom'
# ---- AppX, all users, and provisioned
Get-AppxPackage -AllUsers | Where-Object { $_.Name -match $rx -or $_.Publisher -match 'Lenovo|E046963F|Dolby|Synaptics|Wacom' } | ForEach-Object { Add 'appx' 'AppX (all users)' $_.Name $_.Version $_.Publisher 'Remove-AppxPackage -AllUsers (per user) and Remove-AppxProvisionedPackage' $_.InstallLocation ("PackageFullName=" + $_.PackageFullName + "; SignatureKind=" + $_.SignatureKind) }
Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -match $rx } | ForEach-Object { Add 'appx' 'AppX provisioned (new users)' $_.DisplayName $_.Version '' 'Remove-AppxProvisionedPackage -Online' $_.PackageName '' }
# ---- classic programs (uninstall registry entries)
foreach ($uk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*') {
  Get-ItemProperty $uk | Where-Object { $_.DisplayName -and ($_.DisplayName -match $rx -or $_.Publisher -match 'Lenovo|Dolby|Synaptics|Wacom') } | ForEach-Object {
    Add 'program' 'classic program' $_.DisplayName $_.DisplayVersion $_.Publisher ('uninstall string: ' + $_.UninstallString + $(if ($_.QuietUninstallString) { ' | quiet: ' + $_.QuietUninstallString } else { ' | quiet switch: none registered' })) $_.InstallLocation ('system_component=' + $_.SystemComponent + '; key=' + $_.PSChildName) } }
# ---- services and their owning package (binary path -> program or driver store)
$progs = @($rows | Where-Object { $_.section -eq 'program' })
Get-CimInstance Win32_Service | Where-Object { $_.PathName -match $rx -or $_.DisplayName -match $rx -or $_.Name -match $rx } | ForEach-Object {
  $p = ($_.PathName -replace '^"?([^"]*?\.exe)"?.*$', '$1'); $own = ''; foreach ($g in $progs) { if ($g.owner_or_path -and $p -like ($g.owner_or_path.TrimEnd('\') + '*')) { $own = $g.name; break } }
  if (-not $own) { if ($p -match 'DriverStore') { $own = 'driver store package' } elseif ($p -match 'WindowsApps') { $own = 'AppX package (' + (($p -split '\\')[3]) + ')' } else { $own = '(owner not found by path)' } }
  Add 'service' 'service' $_.Name '' ((Get-Item $p).VersionInfo.CompanyName) ('start type ' + $_.StartMode + ', now ' + $_.State) $p ("display=$($_.DisplayName); owning package: $own") }
# ---- drivers: pnputil, Lenovo and the ones behind the Lenovo services
$cur = $null; $blk = @{}
foreach ($l in (pnputil /enum-drivers)) { if ($l -match '^\s*$') { if ($blk.Count) { if (($blk.Values -join ' ') -match 'Lenovo|Synaptics|Wacom|Dolby|Intel\(R\) Dynamic|Realtek') { Add 'driver' 'driver package' $blk['Original Name'] $blk['Driver Version'] $blk['Provider Name'] 'pnputil /delete-driver (never proposed)' $blk['Published Name'] ('class ' + $blk['Class Name']) }; $blk = @{} } } elseif ($l -match '^\s*([^:]+):\s*(.*)$') { $blk[$Matches[1].Trim()] = $Matches[2].Trim() } }
# ---- System Restore (read-only)
$sr = (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\SystemRestore' -Name DisableSR).DisableSR
$srcfg = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore' -Name RPSessionInterval)
$shadow = (vssadmin list shadowstorage 2>&1) -join ' | '
$rp = @(Get-ComputerRestorePoint -ErrorAction SilentlyContinue)
Add 'restore' 'System Protection' 'System Restore for C:' '' '' 'read-only check' '' ("policy DisableSR=$sr; restore points existing: $($rp.Count) $(if ($rp.Count) { '(latest ' + $rp[-1].CreationTime + ' ' + $rp[-1].Description + ')' }); shadow storage: $shadow")
$rows | Export-Csv -Path $Out -NoTypeInformation -Encoding UTF8
"rows: $($rows.Count) -> $Out"; $rows | Group-Object section | ForEach-Object { '{0}: {1}' -f $_.Name, $_.Count }
