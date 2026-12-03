# readback-lenovo.ps1 (25 Nov): READ-ONLY read-back after the user uninstalled the Lenovo apps himself. Changes nothing.
param([string]$Out = 'C:\HvTest\trace\readback.txt')
$ErrorActionPreference = 'SilentlyContinue'
Remove-Item $Out -ErrorAction SilentlyContinue
function W($m) { $m | Add-Content $Out }
W ("readback at {0}" -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'))
W '=== (1) Lenovo software still installed'
W ('Store packages: ' + ((Get-AppxPackage -AllUsers | Where-Object { $_.Name -match 'Lenovo|E046963F|Vantage' -or $_.Publisher -match 'Lenovo' } | ForEach-Object { $_.Name + ' ' + $_.Version }) -join '; '))
$prog = Get-ItemProperty 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' | Where-Object { $_.DisplayName -match 'Lenovo|Vantage|Dolby|Synaptics|Wacom|ThinkPad' } | ForEach-Object { '{0} {1} ({2})' -f $_.DisplayName, $_.DisplayVersion, $_.Publisher }
W ('Programs: ' + ($prog -join '; '))
W ('"Lenovo Vantage Service" listed: ' + [bool]($prog -match 'Lenovo Vantage Service'))
W '=== (2) KEEP list: PRESENT AND RUNNING or GONE'
foreach ($n in 'LITSSVC', 'IBMPMSVC', 'TPHKLOAD', 'DPRSrv', 'LPlatSvc', 'SynTPEnhService', 'WTabletServiceISD', 'Dolby DAX API Service') { $s = Get-CimInstance Win32_Service -Filter "Name='$n'"; if ($s) { W ('{0}: PRESENT {1}/{2}  {3}' -f $n, $s.StartMode, $s.State, $s.PathName) } else { W ("{0}: GONE" -f $n) } }
$t = Get-ScheduledTask -TaskPath '\Lenovo\Power Manager\' -TaskName 'Background monitor'; W ('task Power Manager Background monitor: ' + $(if ($t) { 'PRESENT enabled=' + $t.Settings.Enabled + ' state=' + $t.State } else { 'GONE' }))
$drv = pnputil /enum-drivers; $names = @(); $cur = ''
foreach ($l in $drv) { if ($l -match 'Original Name:\s*(.+)$') { $cur = $Matches[1].Trim() } elseif ($l -match 'Provider Name:\s*(.+)$') { $names += ('{0} [{1}]' -f $cur, $Matches[1].Trim()) } }
foreach ($d in 'litsdrv.inf', 'ibmpmdrv.inf', 'powermgr.inf', 'fn.inf', 'dprext.inf', 'smartstandbycomponent.inf', 'synpd.inf', 'synhidmini.inf', 'wtabletserviceisd.inf', 'tplcd.inf') { W ('driver {0}: {1}' -f $d, $(if ($names -match [regex]::Escape($d)) { 'PRESENT' } else { 'GONE' })) }
W ('Dolby Atmos app: ' + $(if ($prog -match 'Dolby Atmos Windows APP') { 'PRESENT' } else { 'GONE' }) + '; "Lenovo Pen Settings Service": ' + $(if ($prog -match 'Lenovo Pen Settings') { 'PRESENT' } else { 'GONE' }))
W '=== (3) Lenovo services, tasks, start-up entries, processes, folders'
Get-CimInstance Win32_Service | Where-Object { $_.Name -match 'Lenovo|SmartSense|SUService|LITS|IBMPM|TPHK|DPR|LPlat|Dolby|SynTP|WTablet|Vantage' -or $_.PathName -match 'Lenovo' } | ForEach-Object { W ('service {0}: {1}/{2}' -f $_.Name, $_.StartMode, $_.State) }
Get-ScheduledTask | Where-Object { $_.TaskPath -match 'Lenovo|TVT|Vantage' } | ForEach-Object { W ('task {0}{1}: enabled={2} state={3}' -f $_.TaskPath, $_.TaskName, $_.Settings.Enabled, $_.State) }
foreach ($rk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run') { $k = Get-Item $rk; if ($k) { foreach ($n in $k.GetValueNames()) { W ('startup {0}: {1} = {2}' -f $rk.Split('\')[0], $n, $k.GetValue($n)) } } }
W ('Lenovo-ish processes now: ' + ((Get-Process | Where-Object { $_.ProcessName -match 'Lenovo|Vantage|LSB|SSSvc|ibmpm|LITS|tphk|DPR|SynTP|Dolby|Wacom' } | ForEach-Object { '{0}({1}) cpu {2}s' -f $_.ProcessName, $_.Id, $(try { [math]::Round($_.TotalProcessorTime.TotalSeconds, 1) } catch { '?' }) }) -join ', '))
foreach ($d in 'C:\Program Files (x86)\Lenovo', 'C:\Program Files\Lenovo', 'C:\ProgramData\Lenovo', 'C:\Users\nozzi\AppData\Local\Lenovo', 'C:\Users\nozzi\AppData\Local\Programs\Lenovo') { W ('folder {0}: {1}' -f $d, $(if (Test-Path $d) { (Get-ChildItem $d -Directory | ForEach-Object Name) -join ', ' } else { 'gone' })) }
W '=== (4) drivers'
W ('driver packages now: {0} (the Yoga had 83); Lenovo-published: {1}' -f $names.Count, (($names | Where-Object { $_ -match 'Lenovo' }) -join ' | '))
W '=== (5) Device Manager problems (present devices with an error code)'
$bad = Get-PnpDevice -PresentOnly | Where-Object { $_.Status -ne 'OK' }
W ('devices not OK: {0}' -f @($bad).Count); $bad | ForEach-Object { W ('  {0} | {1} | status {2} | problem {3}' -f $_.FriendlyName, $_.InstanceId, $_.Status, $_.Problem) }
W ('Fn / touchpad: TPHKLOAD ' + (Get-Service TPHKLOAD).Status + ', SynTPEnhService ' + (Get-Service SynTPEnhService).Status + ', processes: ' + ((Get-Process | Where-Object { $_.ProcessName -match 'tphk|SynTP' } | ForEach-Object ProcessName) -join ','))
W 'readback done'
