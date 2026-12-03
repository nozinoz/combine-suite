# who-starts-app.ps1 (26 Nov): READ-ONLY lookup of what starts/restarts the installed Harvesta. Changes nothing.
$ErrorActionPreference = 'SilentlyContinue'
'now ' + (Get-Date)
'--- harvesta_pro processes'
Get-CimInstance Win32_Process -Filter "Name='harvesta_pro.exe'" | % {
  $pp = Get-CimInstance Win32_Process -Filter "ProcessId=$($_.ParentProcessId)"
  $o = Invoke-CimMethod -InputObject $_ -MethodName GetOwner
  'pid {0} session {1} start {2} path {3} cmd [{4}] owner {5}' -f $_.ProcessId, $_.SessionId, $_.CreationDate, $_.ExecutablePath, $_.CommandLine, $o.User
  if ($pp) { '   parent pid {0} name {1} path {2} start {3} cmd [{4}]' -f $pp.ProcessId, $pp.Name, $pp.ExecutablePath, $pp.CreationDate, $pp.CommandLine } else { '   parent pid ' + $_.ParentProcessId + ' not running (exited)' }
}
'--- Run / RunOnce keys'
$keys = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run','HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce','HKLM:\Software\Microsoft\Windows\CurrentVersion\Run','HKLM:\Software\Microsoft\Windows\CurrentVersion\RunOnce','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce','HKCU:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run'
foreach ($k in $keys) { 'KEY ' + $k; $p = Get-ItemProperty $k; if ($p) { $p.PSObject.Properties | ? { $_.Name -notmatch '^PS' } | % { '   {0} = {1}' -f $_.Name, $_.Value } } else { '   (none / not present)' } }
'--- Startup folders'
foreach ($d in "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Startup", "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Startup") { 'DIR ' + $d; Get-ChildItem $d -Force | % { '   ' + $_.Name + '  ' + $_.LastWriteTime } }
'--- scheduled tasks mentioning harvesta (list only)'
Get-ScheduledTask | % { $t = $_; $hit = ($t.TaskName -match 'harvesta') -or ($t.TaskPath -match 'harvesta') -or (($t.Actions | % { $_.Execute + ' ' + $_.Arguments }) -join ' ' -match 'harvesta'); if ($hit) { '{0}{1} state {2} actions [{3}] triggers [{4}]' -f $t.TaskPath, $t.TaskName, $t.State, (($t.Actions | % { $_.Execute + ' ' + $_.Arguments }) -join '; '), (($t.Triggers | % { $_.CimClass.CimClassName }) -join ',') } }
'--- services whose path names harvesta'
Get-CimInstance Win32_Service | ? { $_.PathName -match 'harvesta' } | % { '{0} {1} {2}' -f $_.Name, $_.State, $_.PathName }
'--- end'
