# read-setting.ps1: read-only. Finds saved settings files under a data dir and prints lines matching a pattern, with path and time.
param([string]$Data = 'C:\HvTest\int62\data', [string]$Pattern = 'loop_kl')
'now ' + (Get-Date -Format 'HH:mm:ss')
Get-ChildItem $Data -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in '.json', '.toml', '.ini', '.txt', '.cfg' -and $_.Length -lt 2MB } | ForEach-Object {
  $m = Select-String -Path $_.FullName -Pattern $Pattern -ErrorAction SilentlyContinue
  if ($m) { 'FILE {0} written {1}' -f $_.FullName, $_.LastWriteTime.ToString('HH:mm:ss'); $m | ForEach-Object { '   ' + $_.Line.Trim() } }
}
