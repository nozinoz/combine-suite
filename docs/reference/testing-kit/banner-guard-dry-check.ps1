# banner-guard-dry-check.ps1 (27 Nov): DRY CHECK of banner-without.ps1's guards with a FAKE samp.csv and a DUMMY process (a sleeping powershell; NO Harvesta, NO real heat; for the Mini PC tester, never needed on the Yoga). Own pids only.
# Run:  powershell -NoProfile -ExecutionPolicy Bypass -File banner-guard-dry-check.ps1 [-Kit <folder>] [-Base <work folder>]
# A background writer appends a fresh row to the fake samp.csv every second (columns as hvmon: time,elapsed_s,tempC,zone,...) with the value in value.txt. Cases:
#  B1 stale samp (newest row 40 s old)          -> REFUSE exit 5, no dummy started
#  B2 fresh row with -1                          -> REFUSE exit 5, no dummy started
#  B3 fresh row with non-numeric text            -> REFUSE exit 5, no dummy started
#  B4 hot (75 C) for ~12 s, then 50 C            -> the cool-down gate WAITS (>= 10 s), then launches the dummy, which ends by itself (no stop)
#  B5 97 C after the launch                      -> dummy hard-stopped in about 3-4 s ("96 C for 3 s"), exit 7
#  B6 94 C held                                  -> "93 C for 10 s: plain close" logged; the hidden dummy has no window so the 15 s fallback hard-stops it, exit 7
#  B7 the writer stops mid-run (zone goes stale)  -> "no valid zone during the run: hard stop of own pid", exit 5 or 7
param([string]$Kit = (Split-Path -Parent $MyInvocation.MyCommand.Path), [string]$Base = ('C:\HvCapture\dry-banner-' + (Get-Date -Format 'yyyyMMdd-HHmmss')))
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Base | Out-Null
$samp = Join-Path $Base 'fake-samp.csv'; $val = Join-Path $Base 'value.txt'; $res = Join-Path $Base 'dry-result.txt'; $stopw = Join-Path $Base 'writer.stop'
Remove-Item $res, $stopw -ErrorAction SilentlyContinue
function DryLog($m) { $l = '{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m; Add-Content $res $l; $l }
$own = @()
$writer = {
  param($samp, $val, $stopw)
  'time,elapsed_s,tempC,zone,state' | Set-Content $samp; $n = 0
  while (-not (Test-Path $stopw)) { $n++; $v = (Get-Content $val -ErrorAction SilentlyContinue | Select-Object -Last 1); Add-Content $samp ('{0},{1},{2},fake,running' -f (Get-Date -Format 'HH:mm:ss'), $n, $v); Start-Sleep 1 }
}
function StartWriter { Remove-Item $stopw -ErrorAction SilentlyContinue; $script:wp = Start-Process powershell -ArgumentList '-NoProfile', '-Command', "& { $($writer.ToString()) } '$samp' '$val' '$stopw'" -PassThru -WindowStyle Hidden; $script:own += $script:wp.Id }
function StopWriter { New-Item $stopw -ItemType File -Force | Out-Null; Start-Sleep 2; if ($script:wp -and (Get-Process -Id $script:wp.Id -ErrorAction SilentlyContinue)) { Stop-Process -Id $script:wp.Id -Force -ErrorAction SilentlyContinue } }
function RunBanner([int]$DummySec = 6) {
  $pf = Join-Path $Base 'pids.txt'; Set-Content $pf ''; $lg = Join-Path $Base 'out\banner-without-log.txt'; Remove-Item $lg -ErrorAction SilentlyContinue
  $p = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Kit 'banner-without.ps1'), '-Samp', $samp, '-PidsFile', $pf, '-Out', (Join-Path $Base 'out'), '-DataRoot', (Join-Path $Base 'data'), '-Count', '1', '-Dummy', '-DummySeconds', $DummySec, '-GateMaxSec', '60' -PassThru -WindowStyle Hidden
  $script:own += $p.Id; $script:bp = $p; $script:pf = $pf; $script:lg = $lg
}
function Log { if (Test-Path $lg) { (Get-Content $lg) -join ' | ' } else { '' } }
function WaitEnd([int]$Max = 90) { $null = $script:bp.WaitForExit($Max * 1000); if (-not $script:bp.HasExited) { Stop-Process -Id $script:bp.Id -Force; return 'TIMEOUT' }; return $script:bp.ExitCode }
$fail = 0
# B1 stale
Set-Content $val '50'; 'time,elapsed_s,tempC,zone,state' | Set-Content $samp; Add-Content $samp ('{0},1,50,fake,running' -f (Get-Date).AddSeconds(-40).ToString('HH:mm:ss'))
RunBanner; $c = WaitEnd 30
if ($c -eq 5 -and (Log) -match 'REFUSED' -and -not (Get-Content $pf | Where-Object { $_ })) { DryLog 'B1 PASS: stale samp refused (exit 5), no dummy started' } else { DryLog "B1 FAIL: exit $c; log: $(Log)"; $fail++ }
# B2 -1 ; B3 text  (fresh rows each second from the writer)
foreach ($case in @(@('B2', '-1'), @('B3', 'abc'))) {
  Set-Content $val $case[1]; StartWriter; Start-Sleep 3; RunBanner; $c = WaitEnd 30; StopWriter
  if ($c -eq 5 -and (Log) -match 'REFUSED' -and -not (Get-Content $pf | Where-Object { $_ })) { DryLog ("$($case[0]) PASS: value '$($case[1])' refused (exit 5), no dummy started") } else { DryLog "$($case[0]) FAIL: exit $c; log: $(Log)"; $fail++ }
}
# B4 gate waits
Set-Content $val '75'; StartWriter; Start-Sleep 3; RunBanner 6; Start-Sleep 12; Set-Content $val '50'; $c = WaitEnd 60; StopWriter
$lgt = Log
if ($c -eq 0 -and $lgt -match 'gate OK' -and $lgt -match 'waited (\d+) s' -and [int]$Matches[1] -ge 10) { DryLog ('B4 PASS: the cool-down gate waited ' + $Matches[1] + ' s while the zone was 75 C, then launched; the dummy ended by itself (exit 0)') } else { DryLog "B4 FAIL: exit $c; log: $lgt"; $fail++ }
# B5 hard stop 97 C
Set-Content $val '50'; StartWriter; Start-Sleep 3; RunBanner 40
$t0 = Get-Date; while (((Get-Date) - $t0).TotalSeconds -lt 30 -and -not ((Log) -match 'gate OK')) { Start-Sleep 1 }; Start-Sleep 2; Set-Content $val '97'; $t1 = Get-Date
$c = WaitEnd 40; $dt = [int]((Get-Date) - $t1).TotalSeconds; StopWriter; $lgt = Log
if ($c -eq 7 -and $lgt -match '96 C for 3 s: hard stop' -and $dt -le 8) { DryLog ("B5 PASS: 97 C hard-stopped the own dummy in $dt s (exit 7)") } else { DryLog "B5 FAIL: exit $c after $dt s; log: $lgt"; $fail++ }
# B6 plain close at 94 C
Set-Content $val '50'; StartWriter; Start-Sleep 3; RunBanner 60
$t0 = Get-Date; while (((Get-Date) - $t0).TotalSeconds -lt 30 -and -not ((Log) -match 'gate OK')) { Start-Sleep 1 }; Start-Sleep 2; Set-Content $val '94'
$c = WaitEnd 60; StopWriter; $lgt = Log
if ($c -eq 7 -and $lgt -match '93 C for 10 s: plain close') { DryLog 'B6 PASS: 94 C held logged the plain close of the own dummy (exit 7)' } else { DryLog "B6 FAIL: exit $c; log: $lgt"; $fail++ }
# B7 zone goes stale mid-run
Set-Content $val '50'; StartWriter; Start-Sleep 3; RunBanner 60
$t0 = Get-Date; while (((Get-Date) - $t0).TotalSeconds -lt 30 -and -not ((Log) -match 'gate OK')) { Start-Sleep 1 }; Start-Sleep 2; StopWriter
$c = WaitEnd 60; $lgt = Log
if (($c -eq 7 -or $c -eq 5) -and $lgt -match 'no valid zone during the run') { DryLog "B7 PASS: a zone that went stale mid-run stopped the own dummy (exit $c)" } else { DryLog "B7 FAIL: exit $c; log: $lgt"; $fail++ }
# end: own pids only
foreach ($id in $own) { if (Get-Process -Id $id -ErrorAction SilentlyContinue) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } }
DryLog ('RESULT: ' + $(if ($fail -eq 0) { 'ALL PASS' } else { "$fail FAIL" }) + "; work folder $Base")
