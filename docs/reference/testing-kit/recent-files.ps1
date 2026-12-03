# recent-files.ps1: read-only. Files written in the last N minutes under the given folders (settings candidates).
param([int]$Minutes = 10, [string[]]$Dirs = @('C:\HvTest\int62\data', 'C:\Users\nozzi\AppData\Roaming\Harvesta'), [string]$Skip = 'Analysis|Stripes|\\logs\\')
'now ' + (Get-Date -Format 'HH:mm:ss')
foreach ($d in $Dirs) { Get-ChildItem $d -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -gt (Get-Date).AddMinutes(-$Minutes) -and $_.FullName -notmatch $Skip } | ForEach-Object { '{0} {1} {2}' -f $_.FullName, $_.Length, $_.LastWriteTime.ToString('HH:mm:ss') } }
