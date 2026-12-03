# yoga-inventory.ps1: READ-ONLY inventory. Changes nothing, starts nothing, never opens Music folders.
$ErrorActionPreference = 'SilentlyContinue'
function Sz($p) { $s = (Get-ChildItem -LiteralPath $p -Recurse -Force -File | Measure-Object Length -Sum).Sum; if ($null -eq $s) { $s = 0 }; [math]::Round($s / 1MB, 1) }
'PRECONDITION now ' + (Get-Date -Format 'yyyy-MM-dd HH:mm:ss') + ' host ' + $env:COMPUTERNAME + ' user ' + $env:USERNAME
'harvesta/hvmon/demucs procs: ' + ((Get-Process | Where-Object { $_.Name -match 'harvesta|combine|hvmon|demucs' } | ForEach-Object { '{0}:{1}' -f $_.Name, $_.Id }) -join ', ')
'powershell procs (leftover check): ' + ((Get-Process powershell | ForEach-Object { '{0} start {1}' -f $_.Id, $_.StartTime.ToString('HH:mm:ss') }) -join ', ')
'=== d) free disk'
Get-PSDrive -PSProvider FileSystem | ForEach-Object { '{0}: used {1:N1} GB free {2:N1} GB' -f $_.Name, ($_.Used / 1GB), ($_.Free / 1GB) }
'=== b) C:\HvTest (top level: MB, last write)'
Get-ChildItem C:\HvTest -Force | ForEach-Object { $mb = if ($_.PSIsContainer) { Sz $_.FullName } else { [math]::Round($_.Length / 1MB, 1) }; '{0} MB | {1} | {2}' -f $mb, $_.FullName, $_.LastWriteTime.ToString('yyyy-MM-dd HH:mm') }
'=== other top-level C:\ folders (names only, no recursion)'
Get-ChildItem C:\ -Force -Directory | ForEach-Object { '{0} | {1}' -f $_.FullName, $_.LastWriteTime.ToString('yyyy-MM-dd') }
'=== a) Harvesta/Combine exes, installs, shortcuts (searched in known places, not Music)'
$roots = @('C:\HvTest', 'C:\HvCapture', 'C:\Program Files', 'C:\Program Files (x86)', "$env:LOCALAPPDATA", "$env:APPDATA", "$env:USERPROFILE\Desktop", "$env:USERPROFILE\Downloads", "$env:PUBLIC\Desktop", "$env:ProgramData\Microsoft\Windows\Start Menu", "$env:APPDATA\Microsoft\Windows\Start Menu")
foreach ($r in $roots) { if (Test-Path $r) { Get-ChildItem $r -Recurse -Depth 4 -Force -ErrorAction SilentlyContinue -Include 'harvesta*.exe', '*harvesta*.lnk', 'combine*.exe', '*combine*.lnk', 'unins*.exe' | Where-Object { $_.FullName -notmatch '\\Music' } | ForEach-Object { '{0:N1} MB | {1} | last write {2} | ver {3}' -f ($_.Length / 1MB), $_.FullName, $_.LastWriteTime.ToString('yyyy-MM-dd HH:mm'), $_.VersionInfo.ProductVersion } } }
'--- Harvesta data/install folders by name'
foreach ($r in @("$env:LOCALAPPDATA", "$env:APPDATA", 'C:\Program Files', 'C:\Program Files (x86)', 'C:\ProgramData')) { Get-ChildItem $r -Directory -Force | Where-Object { $_.Name -match 'harvesta|combine|hv' } | ForEach-Object { '{0} MB | {1} | {2}' -f (Sz $_.FullName), $_.FullName, $_.LastWriteTime.ToString('yyyy-MM-dd HH:mm') } }
'=== b) temp, crash dumps, logs'
foreach ($p in @($env:TEMP, 'C:\Windows\Temp', "$env:LOCALAPPDATA\CrashDumps", 'C:\Windows\Minidump', 'C:\Windows\LiveKernelReports')) { if (Test-Path $p) { '{0} MB | {1}' -f (Sz $p), $p } }
Get-ChildItem $env:TEMP -Force | Where-Object { $_.Name -match 'harvesta|hv|demucs|stems|onnx' } | ForEach-Object { '{0} | {1}' -f $_.FullName, $_.LastWriteTime.ToString('yyyy-MM-dd') }
'=== b) scheduled tasks created by us (name match)'
Get-ScheduledTask | Where-Object { $_.TaskName -match 'hv|harvesta|combine|invoke|soak|launch|banner|int6|keep' -and $_.TaskPath -notmatch 'Microsoft' } | ForEach-Object { '{0}{1} | state {2} | author {3}' -f $_.TaskPath, $_.TaskName, $_.State, $_.Author }
'=== b) services that look like ours'
Get-CimInstance Win32_Service | Where-Object { $_.Name -match 'hv|harvesta|combine' -or $_.PathName -match 'HvTest|HvCapture|harvesta' } | ForEach-Object { '{0} | {1} | {2}' -f $_.Name, $_.State, $_.PathName }
'=== c) installed Win32 apps (name | version | publisher | est MB | install date)'
$u = @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*')
Get-ItemProperty $u | Where-Object { $_.DisplayName -and -not $_.SystemComponent } | Sort-Object DisplayName | ForEach-Object { '{0} | {1} | {2} | {3} | {4}' -f $_.DisplayName, $_.DisplayVersion, $_.Publisher, [math]::Round($_.EstimatedSize / 1024, 0), $_.InstallDate }
'=== c) Store apps (non-framework, non-system)'
Get-AppxPackage | Where-Object { -not $_.IsFramework -and $_.SignatureKind -ne 'System' } | Sort-Object Name | ForEach-Object { '{0} | {1} | {2}' -f $_.Name, $_.Version, $_.Publisher }
'=== end ' + (Get-Date -Format 'HH:mm:ss')
