# carbon-uninstall-apply.ps1 (25 Nov): the user's order "uninstall Adobe, Teams, Fanatec, Perplexity" on the Carbon. Each item by its OWN registered uninstaller (MSI /X /qn, registered quiet command, registered HDBox command) or Remove-AppxPackage. No switch guessing, no forced close, no folder deletes.
# Per item: stop if a user-facing program of the group has a window; a timeout kills only the uninstaller process started here (by PID) and the item is left; read back after each. ASCII only.
param([string]$Dir = 'C:\HvTest\prep', [int]$TimeoutMin = 8)
$ErrorActionPreference = 'Continue'
$log = Join-Path $Dir 'carbon-uninstall-log.txt'
function Say($m) { $l = ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m); $l; Add-Content $log $l }
if (@(Get-Process | Where-Object { $_.ProcessName -match 'harvesta_pro|Traktor|rekordbox|Serato|Mixxx' }).Count) { Say 'STOP: a DJ program is running (his)'; exit 3 }
function Listed($name) { foreach ($uk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*') { if (Get-ItemProperty $uk -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq $name }) { return $true } }; return $false }
function WindowedOf($rx) { @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -match $rx -and $_.MainWindowHandle -ne 0 }) }
function Run($exe, $args2, $label) {
  Say "  run: $exe $args2"
  $p = Start-Process -FilePath $exe -ArgumentList $args2 -PassThru
  if (-not $p.WaitForExit($TimeoutMin * 60000)) { Say "  TIMEOUT after $TimeoutMin min: uninstaller pid $($p.Id) (ours) stopped; item left"; try { Stop-Process -Id $p.Id -ErrorAction Stop } catch {}; return $null }
  Say "  exit code $($p.ExitCode)"; return $p.ExitCode
}
$results = New-Object System.Collections.Generic.List[string]
function Item($group, $name, $winRx, [scriptblock]$act, [scriptblock]$gone) {
  Say "ITEM [$group] $name"
  if ($winRx) { $w = WindowedOf $winRx; if ($w.Count) { Say "  LEFT: a program of the group has a window: $(($w | ForEach-Object { $_.ProcessName }) -join ',')"; $results.Add("LEFT|$group|$name|program running"); return } }
  $before = -not (& $gone); if (-not $before) { Say '  not listed (already gone)'; $results.Add("GONE-ALREADY|$group|$name"); return }
  $ec = & $act
  Start-Sleep 3
  if (& $gone) { Say '  READ BACK: gone'; $results.Add("REMOVED|$group|$name|exit $ec") } else { Say '  READ BACK: STILL LISTED -> left for the user (Settings > Apps)'; $results.Add("LEFT|$group|$name|still listed after uninstaller, exit $ec") }
}
function MsiGone($guid) { -not (Test-Path "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$guid") -and -not (Test-Path "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\$guid") }
function MsiRemove($guid) { Run 'msiexec.exe' "/x $guid /qn /norestart" $guid }
# ---- ADOBE
Item 'ADOBE' 'Adobe Acrobat (64-bit) 26.003.22110' 'Acrobat|AcroRd|Photoshop|Illustrator|Premiere|Audition|AdobeAudition|Media Encoder|Creative Cloud' { MsiRemove '{AC76BA86-1033-1033-7760-BC15014EA700}' } { MsiGone '{AC76BA86-1033-1033-7760-BC15014EA700}' }
Item 'ADOBE' 'AdobeAcrobatReaderCoreApp 26.0.0.1 (Appx + provisioned)' '' { $r = 'ok'; foreach ($a in (Get-AppxPackage -AllUsers -Name AdobeAcrobatReaderCoreApp)) { try { Remove-AppxPackage -Package $a.PackageFullName -AllUsers -ErrorAction Stop } catch { Say "  appx: $($_.Exception.Message)"; $r = 'err' } }; foreach ($a in (Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -eq 'AdobeAcrobatReaderCoreApp' })) { try { Remove-AppxProvisionedPackage -Online -PackageName $a.PackageName -ErrorAction Stop | Out-Null } catch { Say "  provisioned: $($_.Exception.Message)"; $r = 'err' } }; $r } { -not (Get-AppxPackage -AllUsers -Name AdobeAcrobatReaderCoreApp) -and -not (Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -eq 'AdobeAcrobatReaderCoreApp' }) }
$hd = 'C:\Program Files (x86)\Common Files\Adobe\Adobe Desktop Common\HDBox\Uninstaller.exe'
foreach ($n in 'Adobe Photoshop 2022', 'Adobe Illustrator 2022', 'Adobe Premiere Pro 2023', 'Adobe Audition 2022', 'Adobe Media Encoder 2022', 'UXP WebView Support') {
  $e = Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq $n } | Select-Object -First 1
  $nm = $n; $ver = $e.DisplayVersion; $us = [string]$e.UninstallString
  $act = { if ($us -match '^"([^"]+)"\s*(.*)$') { Run $Matches[1] $Matches[2] $nm } else { Say '  cannot parse the registered command'; $null } }.GetNewClosure()
  $gn = { -not (Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq $nm }) }.GetNewClosure()
  Item 'ADOBE' "$nm $ver (registered HDBox command)" 'Photoshop|Illustrator|Premiere|Audition|Media Encoder|Creative Cloud' $act $gn
}
Say 'ITEM [ADOBE] Adobe Creative Cloud 5.8.0.592: its registered command has NO quiet switch; not run (no guessing) -> left for the user'; $results.Add('LEFT|ADOBE|Adobe Creative Cloud 5.8.0.592|no quiet switch registered; Creative Cloud Uninstaller.exe needs its window')
# ---- TEAMS
Item 'TEAMS' 'Teams Machine-Wide Installer 1.5.0.8070' 'ms-teams|Teams' { MsiRemove '{731F6BAA-A986-45A4-8936-7C3AAAAA760B}' } { MsiGone '{731F6BAA-A986-45A4-8936-7C3AAAAA760B}' }
Item 'TEAMS' 'Microsoft Teams Meeting Add-in for Microsoft Office 1.25.28902' 'OUTLOOK|WINWORD|EXCEL|POWERPNT' { MsiRemove '{A7AB73A3-CB10-4AA5-9D38-6AEFFBDE4C91}' } { MsiGone '{A7AB73A3-CB10-4AA5-9D38-6AEFFBDE4C91}' }
$results.Add('LEFT|TEAMS|Microsoft Teams VDI Citrix plugin 26.29.1.4|Citrix set, not in the order (left, listed)')
# ---- FANATEC
Item 'FANATEC' 'FanatecApp 1.0.0 (registered quiet command)' 'FanatecUI|FanatecApp' { Run 'C:\ProgramData\Package Cache\{8d30760c-b586-4560-b658-48041b931f5b}\FanatecAppInstaller.exe' '/uninstall /quiet' 'FanatecApp' } { -not (Listed 'FanatecApp') }
Item 'FANATEC' 'FANATEC driver package 0.51.9 (MSI)' 'FanatecUI|FanatecApp' { MsiRemove '{F6A28FA9-93DF-4507-B327-3BCDA7660D00}' } { MsiGone '{F6A28FA9-93DF-4507-B327-3BCDA7660D00}' }
# ---- PERPLEXITY
$results.Add('LEFT|PERPLEXITY|Perplexity|no uninstall entry and no Appx found; only the HKCU Run entry and folder %LOCALAPPDATA%\Programs\Perplexity (not deleted by hand)')
# ---- read back leftovers (listed only)
Say '--- READ BACK (listed only)'
foreach ($rx in 'Adobe|Acrobat|Creative Cloud', 'Teams', 'Fanatec', 'Perplexity') {
  Say ("programs matching '$rx': " + (@(foreach ($uk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*') { Get-ItemProperty $uk -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match $rx } | ForEach-Object { "$($_.DisplayName) $($_.DisplayVersion)" } }) -join '; '))
  Say ("services: " + ((Get-CimInstance Win32_Service | Where-Object { "$($_.Name) $($_.DisplayName) $($_.PathName)" -match $rx } | ForEach-Object { "$($_.Name)=$($_.State)/$($_.StartMode)" }) -join '; '))
  Say ("tasks: " + ((Get-ScheduledTask | Where-Object { "$($_.TaskPath)$($_.TaskName)" -match $rx } | ForEach-Object { "$($_.TaskPath)$($_.TaskName)=$($_.State)" }) -join '; '))
  Say ("run entries: " + (@(foreach ($rk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run') { $k = Get-Item $rk -ErrorAction SilentlyContinue; if ($k) { foreach ($v in $k.GetValueNames()) { if ("$v $($k.GetValue($v))" -match $rx) { $v } } } }) -join '; '))
}
Say ("folders: " + ((@('C:\Program Files\Adobe', 'C:\Program Files (x86)\Adobe', 'C:\ProgramData\Adobe', 'C:\Program Files\Fanatec', 'C:\Program Files\Teams Installer', 'C:\Program Files (x86)\Teams Installer', "$env:LOCALAPPDATA\Microsoft\Teams", "$env:LOCALAPPDATA\Programs\Perplexity") | Where-Object { Test-Path $_ }) -join '; '))
Say ("Fanatec drivers (pnputil): " + ((pnputil /enum-drivers | Select-String 'Original Name' | Where-Object { $_ -match 'fwfilter|fwvirtual|mchpcdc' }) -join '; '))
'=== RESULTS ==='; $results; '=== END RESULTS ==='
