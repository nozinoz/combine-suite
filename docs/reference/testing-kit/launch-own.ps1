# launch-own.ps1 (v2, 25 Nov): start OUR test app inside the SIGNED-IN USER'S session, only if nobody else's harvesta_pro runs; record its PID. Standing rules: stop only what we started, by PID; never start from an ssh shell (session 0 has no desktop: the app panics with "Surface::configure: Invalid surface").
# v3 (27 Nov): -EnvPairs 'NAME=0;NAME=1' sets environment variables for the LAUNCHED PROCESS ONLY (never machine/user env, never persisted), whitelist HARVESTA_LOOP_SHARED / HARVESTA_LOOP_SPLIT / HARVESTA_LOOP_INSTANT, values 0 or 1; anything else REFUSES (exit 8), nothing started. The three names not given are REMOVED from the child's env (so unset = the build default). The env passed is written into launch-result.txt ('env passed: ...'). -PrintOnly: validate, check the exe exists (exit 9 if not) and PRINT to stdout the env that WOULD be passed plus the names removed; creates no folder and writes/deletes no file; starts nothing. Exit codes: 8 bad env pair, 9 exe not found.
# From an ssh shell (session 0) it starts the app through a one-shot INTERACTIVE scheduled task (session-lib.ps1); from the user's own session it starts it directly. REFUSES (writes launch-result.txt, exit code) when: nobody is signed in; another harvesta_pro runs; the started process is not in the user's session.
param([string]$Exe, [string]$Args2 = '', [string]$Data = '', [string]$Base = 'C:\HvTest\int54', [string]$Note = '', [string]$ProcName = 'harvesta_pro', [switch]$ForceTask, [string]$EnvPairs = '', [switch]$PrintOnly)
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
. (Join-Path $here 'session-lib.ps1')
$res = Join-Path $Base 'launch-result.txt'; $argsFile = Join-Path $Base 'launch-args.json'
$allowed = 'HARVESTA_LOOP_SHARED', 'HARVESTA_LOOP_SPLIT', 'HARVESTA_LOOP_INSTANT'; $envList = @(); $envBad = ''
if ($EnvPairs) { foreach ($pair in ($EnvPairs -split ';')) { if (-not $pair.Trim()) { continue }; $kv = $pair.Trim() -split '=', 2
  if ($kv.Count -ne 2 -or $allowed -cnotcontains $kv[0] -or $kv[1] -cnotmatch '^[01]$') { $envBad = $pair; break }; $envList += ('{0}={1}' -f $kv[0], $kv[1]) } }
function Write-Refusal([string]$m, [int]$code) { if ($PrintOnly) { $m } else { New-Item -ItemType Directory -Force $Base | Out-Null; $m | Set-Content $res }; exit $code }
if ($envBad) { Write-Refusal "REFUSED: env pair '$envBad' is not allowed (only HARVESTA_LOOP_SHARED, HARVESTA_LOOP_SPLIT, HARVESTA_LOOP_INSTANT = 0 or 1): nothing started" 8 }
if (-not $Exe -or -not (Test-Path -LiteralPath $Exe -PathType Leaf)) { Write-Refusal "REFUSED: exe not found: '$Exe': nothing started" 9 }
$envNames = $envList | ForEach-Object { ($_ -split '=')[0] }; $envRemoved = @($allowed | Where-Object { $envNames -cnotcontains $_ })
$envText = if ($envList.Count) { $envList -join ' ' } else { '(none given)' }
$envText += '; removed from the child env (= build default): ' + $(if ($envRemoved.Count) { $envRemoved -join ' ' } else { '(none)' })
if ($PrintOnly) { "PRINT ONLY (exe found; no folder created, no file written): env that would be passed: $envText; exe $Exe; nothing started"; exit 0 }
New-Item -ItemType Directory -Force $Base | Out-Null
Remove-Item $res -ErrorAction SilentlyContinue
@{ Exe = $Exe; Args2 = $Args2; Data = $Data; Note = $Note; Base = $Base; ProcName = $ProcName; EnvPairs = ($envList -join ';') } | ConvertTo-Json | Set-Content $argsFile
$exp = Get-UserExplorer
if (-not $exp) { 'REFUSED: no signed-in user (no explorer.exe): nothing started' | Set-Content $res; exit 4 }
$inner = Join-Path $here 'launch-inner.ps1'
if ((Get-Process -Id $PID).SessionId -eq $exp.SessionId -and -not $ForceTask) { & $inner -ArgsFile $argsFile }
else {
  $r = Invoke-InUserSession -Name 'launch-own' -Script $inner -ScriptArgs "-ArgsFile `"$argsFile`"" -TimeoutSec 60
  if ($r -match '^REFUSED') { $r | Set-Content $res; exit 4 }
  $t0 = Get-Date; while (-not (Test-Path $res) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep 1 }
  if (Test-Path $res) { Add-Content $res ("(launched through an interactive task: " + $r + ")") } else { 'NO RESULT from the interactive task within 30 s: check the task and the session' | Set-Content $res; exit 7 }
}
