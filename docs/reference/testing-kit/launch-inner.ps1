# launch-inner.ps1: does the actual start; must run INSIDE the signed-in user's session (launch-own.ps1 arranges that). Writes owned.pid and launch-result.txt in Base.
param([string]$ArgsFile)
$j = Get-Content $ArgsFile -Raw | ConvertFrom-Json
$base = $j.Base; $pidFile = Join-Path $base 'owned.pid'; $res = Join-Path $base 'launch-result.txt'
$procName = if ($j.ProcName) { $j.ProcName } else { 'harvesta_pro' }
$exp = Get-Process explorer -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1
if (-not $exp) { 'REFUSED: no explorer.exe (nobody signed in): nothing started' | Set-Content $res; exit 4 }
$mySession = (Get-Process -Id $PID).SessionId
if ($mySession -ne $exp.SessionId -and -not $j.AllowOtherSession) { "REFUSED: this process runs in session $mySession but the signed-in user is in session $($exp.SessionId): nothing started" | Set-Content $res; exit 5 }
$other = @(Get-Process $procName -ErrorAction SilentlyContinue)
if ($other.Count) { "REFUSED: $procName already running (pid $($other.Id -join ',')): it is not ours, nothing started" | Set-Content $res; exit 3 }
Remove-Item $pidFile -ErrorAction SilentlyContinue
if ($j.Data) { New-Item -ItemType Directory -Force $j.Data | Out-Null; $env:HARVESTA_DATA_DIR = $j.Data }
if ($j.Note) { New-Item -ItemType Directory -Force $j.Note | Out-Null; $env:HARVESTA_NOTE_DIR = $j.Note }
# v3: whitelisted switches, this process (and so the child) only; the three names not given are removed (= build defaults). Re-validated here.
$envAllowed = 'HARVESTA_LOOP_SHARED', 'HARVESTA_LOOP_SPLIT', 'HARVESTA_LOOP_INSTANT'; $envSet = @()
foreach ($pair in ([string]$j.EnvPairs -split ';')) { if (-not $pair) { continue }; $kv = $pair -split '=', 2
  if ($kv.Count -ne 2 -or $envAllowed -cnotcontains $kv[0] -or $kv[1] -cnotmatch '^[01]$') { "REFUSED: env pair '$pair' is not allowed: nothing started" | Set-Content $res; exit 8 }; $envSet += $pair }
foreach ($n in $envAllowed) { Remove-Item "Env:$n" -ErrorAction SilentlyContinue }
foreach ($pair in $envSet) { $kv = $pair -split '=', 2; Set-Item "Env:$($kv[0])" $kv[1] }
$a = if ($j.Args2) { $j.Args2.Split(' ') } else { @() }
$p = if ($a.Count) { Start-Process $j.Exe -ArgumentList $a -PassThru } else { Start-Process $j.Exe -PassThru }
Start-Sleep 1; $p.Refresh()
$sid = try { (Get-Process -Id $p.Id -ErrorAction Stop).SessionId } catch { -1 }
$p.Id | Set-Content $pidFile
"started pid $($p.Id) in session $sid (explorer session $($exp.SessionId))" | Set-Content $res
"env passed: " + $(if ($envSet.Count) { $envSet -join ' ' } else { '(none given)' }) + '; removed from the child env (= build default): ' + $(($envAllowed | Where-Object { ($envSet | ForEach-Object { ($_ -split '=')[0] }) -cnotcontains $_ }) -join ' ') | Add-Content $res
if ($sid -ne -1 -and $sid -ne $exp.SessionId) { [void](Get-Process -Id $p.Id).CloseMainWindow(); "REFUSED AFTER START: the started process is in session $sid, not the user's session $($exp.SessionId); asked it to close" | Add-Content $res; exit 6 }
