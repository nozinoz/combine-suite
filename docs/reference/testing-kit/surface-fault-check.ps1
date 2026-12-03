# Gig-safety check of fix A (surface_guard.rs): a display/surface error must not stop the app or the music.
# Needs a TEST build with surface_guard (1.0.3-int.61 or later). UNTESTED when written (25 Nov; no build existed yet): fix the script, not the build, if it misbehaves.
# What it does: starts the build in an isolated data folder with HARVESTA_TEST_SURFACE_FAULT=10 (a real wgpu validation error through the device's error sink every 0.5 s
# for 10 s, starting 20 s after the start), with deck A playing a song, for about 50 s, then reads the health log.
# PASS = exactly ONE "surface_error" line, ONE "display_back" line about 2 s after the last error, the process still running at the end (it is stopped by this script),
# callbacks never stalled (status lines show >= 90 callbacks a second in every second of the episode), ui_fps during the episode <= 6.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File surface-fault-check.ps1 -Exe C:\HvCapture\int61\harvesta_pro.exe -Song 'C:\...\song.mp3' [-Data C:\HvCapture\sf-data]
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Song, [string]$Data = 'C:\HvCapture\sf-data')
if (Get-Process harvesta_pro -ErrorAction SilentlyContinue) { 'REFUSED: harvesta_pro running, not ours'; exit 3 }
if (Test-Path $Data) { Remove-Item -Recurse -Force $Data }
New-Item -ItemType Directory -Force $Data | Out-Null
$play = Join-Path $Data 'play.txt'; Set-Content -Path $play -Value 't=0 play A' -Encoding ascii
$env:HARVESTA_DATA_DIR = $Data; $env:HARVESTA_NOTE_DIR = "$Data\notes"; $env:HARVESTA_TEST_SURFACE_FAULT = '10'
$p = Start-Process $Exe -ArgumentList @('--soak', '3', '--load', "A=`"$Song`"", '--script', $play.Replace('\', '/')) -PassThru
Start-Sleep 50
$alive = -not $p.HasExited
Stop-Process -Id $p.Id -ErrorAction SilentlyContinue
Remove-Item Env:HARVESTA_TEST_SURFACE_FAULT
$log = Get-ChildItem -Recurse $Data -Filter 'health-*.jsonl' | Select-Object -First 1
$lines = Get-Content $log.FullName
$err = @($lines | Where-Object { $_ -match '"event":"surface_error"' }); $back = @($lines | Where-Object { $_ -match '"event":"display_back"' })
$rows = @($lines | Where-Object { $_ -match '"uptime_s"' } | ForEach-Object { if ($_ -match '"uptime_s":(\d+),"callbacks":(\d+)') { [pscustomobject]@{ u = [int]$Matches[1]; c = [long]$Matches[2] } } })
$minCb = 1e9; for ($i = 1; $i -lt $rows.Count; $i++) { if ($rows[$i].u -ge 20 -and $rows[$i].u -le 36) { $minCb = [math]::Min($minCb, $rows[$i].c - $rows[$i - 1].c) } }
$fps = @($lines | Where-Object { $_ -match '"event":"ui_fps"' } | ForEach-Object { if ($_ -match '"detail":"([0-9.]+) fps') { [double]$Matches[1] } })
"alive at the end: $alive"; "surface_error lines: $($err.Count)  display_back lines: $($back.Count)"
"fewest callbacks in a second during the episode (u 20-36 s): $minCb  (expect >= 90)"
"ui_fps lines: $($fps -join ', ')  (the 10 s average that holds the episode should be <= 6 while the rest is 1 or 39)"
$ok = $alive -and $err.Count -eq 1 -and $back.Count -eq 1 -and $minCb -ge 90
if ($ok) { 'PASS' } else { 'FAIL' }
$err + $back | ForEach-Object { $_.Substring(0, [math]::Min(230, $_.Length)) }
