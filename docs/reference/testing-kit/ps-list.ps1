# ps-list.ps1: read-only list of powershell.exe / harvesta_pro.exe processes with start time and command line
Get-CimInstance Win32_Process | Where-Object { $_.Name -in 'powershell.exe','harvesta_pro.exe' } | ForEach-Object {
  $c = [string]$_.CommandLine; 'pid {0} parent {1} {2} start {3} session {4} :: {5}' -f $_.ProcessId, $_.ParentProcessId, $_.Name, $_.CreationDate.ToString('HH:mm:ss'), $_.SessionId, $c.Substring(0, [math]::Min(230, $c.Length))
}
