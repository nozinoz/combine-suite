# Stems-banner screenshots (deck pill / stripe line), with and without the stems model: the app's own --screenshot mode, ISOLATED data folder per case, no foreground needed.
# Used on 25 Nov for int.57 (s13) and int.58 (s16). Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File banner-screenshots.ps1 -Exe C:\HvCapture\int60\harvesta_pro.exe -Song 'C:\...\song.mp3' -Out C:\HvCapture\shots-int60
# 12 files: stem-{with,without}-model-{Full,Small,Micro,ParallelSlim,ParallelFull,Extended4Adv}.png (1280x990). "with" = the models folder of THIS machine's real data folder
# (-ModelSource, default %APPDATA%\Harvesta\models: htdemucs.onnx, onnxruntime.dll and the vcruntime/msvcp dlls) COPIED into the isolated folder (about 310 MB a case: delete the run folder when done); "without" = an empty models folder.
# Command line per case (what the script runs):  harvesta_pro.exe --layout <Essential|Extended> [--decks 4] --deck-size "<Full|Small|Micro|Parallel Slim|Parallel Full|Advanced>" --stemdeck A="<song>" --screenshot "<png>"
# with HARVESTA_DATA_DIR=<folder> and HARVESTA_NOTE_DIR=<folder>notes
# set for that process only. The app writes the PNG and exits on its own (about 8-15 s).
# Rules: refuses when another harvesta_pro runs; waits for ITS OWN previous process by PID; never stops a foreign one. What to look at: the pill on Full/Advanced decks (on the waveform),
# the one-line stripe text on Small/Micro/Parallel; with the model the text is "Making stems: starting ... / Rough stems playing ..."; without it "Stems model missing: ...".
# -DataRoot: where the per-case isolated data folders go; this run makes its OWN run-stamped folder inside it and deletes nothing it did not create.
# -ModelSource: the folder the model files are COPIED from.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Song, [string]$Out = 'C:\HvCapture\banner-shots',
      [string]$DataRoot = 'C:\HvCapture\banner-data', [string]$ModelSource = (Join-Path $env:APPDATA 'Harvesta\models'))
$ErrorActionPreference = 'Continue'
$exe = $Exe; $song = $Song; $out = $Out
New-Item -ItemType Directory -Force $out | Out-Null
$real = $ModelSource
$runRoot = Join-Path $DataRoot ('run-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Force $runRoot | Out-Null
$cases = @(
  @{ n = 'Full';          layout = 'Essential'; size = 'Full';          decks = $null },
  @{ n = 'Small';         layout = 'Essential'; size = 'Small';         decks = $null },
  @{ n = 'Micro';         layout = 'Essential'; size = 'Micro';         decks = $null },
  @{ n = 'ParallelSlim';  layout = 'Essential'; size = 'Parallel Slim'; decks = $null },
  @{ n = 'ParallelFull';  layout = 'Essential'; size = 'Parallel Full'; decks = $null },
  @{ n = 'Extended4Adv';  layout = 'Extended';  size = 'Advanced';      decks = '4' }
)
foreach ($model in 'with', 'without') {
  foreach ($c in $cases) {
    # my own previous screenshot process may still be closing: wait for it by PID; any OTHER harvesta_pro is not mine: refuse
    if ($lastPid) { for ($w = 0; $w -lt 40 -and (Get-Process -Id $lastPid -ErrorAction SilentlyContinue); $w++) { Start-Sleep -Milliseconds 500 } }
    # a foreign harvesta_pro is not mine and is never stopped: wait for it to go (up to 3 minutes), else refuse
    for ($w = 0; $w -lt 180 -and (Get-Process harvesta_pro -ErrorAction SilentlyContinue); $w++) { Start-Sleep -Seconds 1 }
    $others = @(Get-Process harvesta_pro -ErrorAction SilentlyContinue)
    if ($others.Count) { "REFUSED: harvesta_pro already running (pid $($others.Id -join ',')), not mine: stopping"; exit 3 }
    $data = Join-Path $runRoot "$model-$($c.n)"   # new for this run: nothing is deleted
    $models = Join-Path $data 'Harvesta\models'
    New-Item -ItemType Directory -Force $models | Out-Null
    if ($model -eq 'with') {
      foreach ($f in 'htdemucs.onnx', 'onnxruntime.dll', 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item -Path (Join-Path $real $f) -Destination (Join-Path $models $f) -ErrorAction Stop
      }
    }
    $png = Join-Path $out "stem-$model-model-$($c.n).png"
    $env:HARVESTA_DATA_DIR = $data
    $env:HARVESTA_NOTE_DIR = "$data\notes"
    $a = @('--layout', $c.layout)
    if ($c.decks) { $a += @('--decks', $c.decks) }
    $a += @('--deck-size', "`"$($c.size)`"", '--stemdeck', "A=`"$song`"", '--screenshot', "`"$png`"")
    $p = Start-Process $exe -ArgumentList $a -PassThru
    $lastPid = $p.Id
    $null = $p.WaitForExit(90000)
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force; "TIMEOUT $model $($c.n)" }
    Remove-Item Env:HARVESTA_DATA_DIR; Remove-Item Env:HARVESTA_NOTE_DIR
    "$model $($c.n) : $(if (Test-Path $png) { (Get-Item $png).Length } else { 'no file' })"
  }
}
