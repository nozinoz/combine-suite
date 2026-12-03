# End-of-track notice check (HV end-notice): runs the script end-of-track-playkey.txt in a --soak run with deck A loaded, in an ISOLATED data folder, then prints the lines to read.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File end-of-track-run.ps1 -Exe C:\HvCapture\int59\harvesta_pro.exe -Song 'C:\...\song.mp3' -Data C:\HvCapture\eot-data
# Needs a build that has the playkey verb (int.59 or later). Refuses when another harvesta_pro runs; stops only its own PID.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Song, [string]$Data = 'C:\HvCapture\eot-data', [string]$Script = (Join-Path $PSScriptRoot 'end-of-track-playkey.txt'))
if (Get-Process harvesta_pro -ErrorAction SilentlyContinue) { 'REFUSED: harvesta_pro running, not ours'; exit 3 }
if (Test-Path $Data) { Remove-Item -Recurse -Force $Data }
New-Item -ItemType Directory -Force $Data | Out-Null
$env:HARVESTA_DATA_DIR = $Data; $env:HARVESTA_NOTE_DIR = "$Data\notes"
$p = Start-Process $Exe -ArgumentList @('--soak', '3', '--load', "A=`"$Song`"", '--script', $Script.Replace('\', '/')) -PassThru
Start-Sleep 24
Stop-Process -Id $p.Id
Start-Sleep 2
$log = Get-ChildItem -Recurse $Data -Filter 'health-*.jsonl' | Select-Object -First 1
Select-String -Path $log.FullName -Pattern '"event":"script"|"event":"deck_play"' | ForEach-Object { $_.Line.Substring(0, [math]::Min(230, $_.Line.Length)) }
# EXPECTED (read these): at t=2 CUE on a paused deck mid-track logs "started ... stopped" (the preview, as always); at t=4 and t=8 PLAY pressed at the end logs "a press of PLAY was ignored: end of the track" (then the engine's "stays stopped ... end of the track was reached"); at t=6 and t=9 CUE after the jump to the end logs NO started/stopped lines (no preview) and the stored cue (50 s) is unchanged. The status-line text "Deck A: End of the track: press CUE, move the playhead or load a track" is on the screen only (not in the log).
