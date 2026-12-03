<#
.SYNOPSIS
  HV-136: the screenshot run for dark-booth mode. For each tint (red, amber, dim) and with booth mode off, it
  takes the same pictures of the main screen, so the look of every signal can be compared side by side.

.DESCRIPTION
  Uses the app's own --screenshot runs (they save nothing: no settings, collection or History) with two hooks that
  only exist in screenshot runs: --booth red|amber|dim and --cheat (the cheat sheet held), and --devices
  (the Devices page with the pre-gig check). Run it on the Yoga from the signed-in user's session (a window is needed;
  the picture is the app's own render, so the dx12 backend is the one to use).

  Scenes (each in off, red, amber, dim):
    decks      two decks playing                          --load A,B + play
    stems      a Stem Deck with two stems muted           --stemdeck A + stem mutes
    clip       the main meter forced 3 dB past 0 (--clip): the word CLIP
    nodevices  no MIDI device and no controller (--no-devices none, forced whatever is plugged in): the cross beside both icons
    somedevices  no MIDI device, some controllers missing (--no-devices some): the cross beside MIDI, the "!" beside the controller icon
    endflash   Track End Warning held lit (--end-flash), two decks playing
    loop       a loop set on a playing deck               loop A auto 3
    fx         an FX unit assigned and on                 fx 1 on A
    prefs      Preferences > Global Settings (the booth block)
    pregig     the Devices page with the pre-gig check
    browser    the browser with a preview row             preview <file>
    cheat      the cheat sheet held                       --cheat

.PARAMETER Exe
  The harvesta.exe to run.
.PARAMETER TrackA / TrackB
  Two music files to load (read only; nothing is written to them). Pick two different songs.
.PARAMETER Out
  The folder for the pictures (default: booth-shots next to this script's repo, not committed).
.PARAMETER Size
  The window size, as in the visual captures (default 1920x1080).

.EXAMPLE
  .\tools\booth-shots.ps1 -Exe C:\Harvesta\harvesta.exe -TrackA 'C:\HvTest\songs\a.mp3' -TrackB 'C:\HvTest\songs\b.mp3'

  After the run, after the pictures: also hold F8 (the cheat sheet) and press F9 (booth on / off) in the real window
  and check that neither moves the focus to the window's system menu, and that the next key press (say Q, play deck A)
  still works.
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$TrackA,
    [Parameter(Mandatory = $true)][string]$TrackB,
    [string]$Out = (Join-Path (Split-Path $PSScriptRoot -Parent) 'booth-shots'),
    [string]$Size = '1920x1080'
)
$ErrorActionPreference = 'Stop'
foreach ($f in $Exe, $TrackA, $TrackB) { if (-not (Test-Path $f)) { throw "Not found: $f" } }
New-Item -ItemType Directory -Force $Out | Out-Null
$tmp = Join-Path $env:TEMP 'booth-shots-scripts'
New-Item -ItemType Directory -Force $tmp | Out-Null

# a script is written once for each scene that needs one (all actions within the first 1.5 seconds: the picture is taken
# after about 2 seconds of frames)
function Script($name, $lines) {
    $p = Join-Path $tmp "$name.txt"
    [IO.File]::WriteAllText($p, ($lines -join "`n") + "`n")
    return $p
}
$sDecks = Script 'decks' @('t=0.2 play A', 't=0.2 play B')
$sStems = Script 'stems' @('t=0.2 play A', 't=0.4 stem A 1 0', 't=0.4 stem A 3 0')
$sLoop  = Script 'loop' @('t=0.2 play A', 't=0.2 play B', 't=0.8 loop A auto 3')
$sFx    = Script 'fx' @('t=0.2 play A', 't=0.2 play B', 't=0.6 fx 1 on A')
$sPrev  = Script 'preview' @('t=0.2 play A', "t=0.6 preview `"$TrackB`"")

$scenes = @(
    @{ n = 'decks';   a = @('--load', "A=$TrackA,B=$TrackB", '--script', $sDecks) },
    @{ n = 'stems';   a = @('--stemdeck', "A=$TrackA", '--load', "B=$TrackB", '--script', $sStems) },
    @{ n = 'loop';    a = @('--load', "A=$TrackA,B=$TrackB", '--script', $sLoop) },
    @{ n = 'fx';      a = @('--load', "A=$TrackA,B=$TrackB", '--script', $sFx) },
    @{ n = 'prefs';   a = @('--prefs', '12') },
    @{ n = 'pregig';  a = @('--devices') },
    @{ n = 'browser'; a = @('--load', "A=$TrackA", '--script', $sPrev) },
    @{ n = 'endflash'; a = @('--load', "A=$TrackA,B=$TrackB", '--script', $sDecks, '--end-flash') },
    @{ n = 'clip';    a = @('--load', "A=$TrackA,B=$TrackB", '--script', $sDecks, '--clip') },
    @{ n = 'nodevices'; a = @('--load', "A=$TrackA", '--script', $sDecks, '--no-devices', 'none') },
    @{ n = 'somedevices'; a = @('--load', "A=$TrackA", '--script', $sDecks, '--no-devices', 'some') },
    @{ n = 'cheat';   a = @('--load', "A=$TrackA,B=$TrackB", '--script', $sDecks, '--cheat') }
)
$tints = @($null, 'red', 'amber', 'dim')

$env:WGPU_BACKEND = 'dx12'
$log = @()
foreach ($s in $scenes) {
    foreach ($t in $tints) {
        $tag = if ($t) { $t } else { 'off' }
        $png = Join-Path $Out "$($s.n)-$tag.png"
        $runArgs = @('--screenshot', $png, '--size', $Size, '--main') + $s.a
        if ($t) { $runArgs += @('--booth', $t) }
        $p = Start-Process -FilePath $Exe -ArgumentList $runArgs -PassThru -Wait -WindowStyle Normal
        $ok = Test-Path $png
        $log += "{0,-8} {1,-6} exit {2} {3}" -f $s.n, $tag, $p.ExitCode, $(if ($ok) { "$([math]::Round((Get-Item $png).Length / 1KB)) KB" } else { 'NO PICTURE' })
    }
}
$log | Set-Content (Join-Path $Out 'booth-shots.txt')
$log
$missing = @($log | Where-Object { $_ -match 'NO PICTURE' }).Count
if ($missing) { Write-Warning "$missing picture(s) missing: see $Out\booth-shots.txt" }
else { Write-Host "All $($log.Count) pictures are in $Out" }
