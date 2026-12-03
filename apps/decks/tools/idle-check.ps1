<#
.SYNOPSIS
  Is the laptop free for a test? (HV-041's check, `runs\hv041chk.ps1` on the laptop.)

.DESCRIPTION
  Prints one line: the time, a state and the facts behind it.
    BUSY       a DJ app runs (Harvesta, Traktor, rekordbox, Serato, Mixxx)
    ACTIVE     someone used the keyboard or mouse in the last 3 minutes
    DB2ABSENT  free, but the Xone:DB2 is not on USB (logged once in config-changes)
    FREE       nobody at it, nothing playing, the DB2 there

  Idle time comes from GetLastInputInfo: the last keyboard or mouse input of the session this
  runs in. Run it in the signed-in user's session (a scheduled task, as tools\laptop-run.ps1
  does); over SSH it sees the SSH session, which has no input, and says so. quser's IDLE TIME
  (the old check) never read "free" while Mouse Without Borders kept the console session
  connected (overnight 2026-11-08). Nothing is changed but the one log line.
#>
$ErrorActionPreference = 'SilentlyContinue'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Idle {
  [StructLayout(LayoutKind.Sequential)] public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
  [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO i);
  [DllImport("kernel32.dll")] static extern uint GetTickCount();
  // milliseconds since the last input of this session; -1 when Windows does not say
  public static long Ms() {
    var i = new LASTINPUTINFO(); i.cbSize = (uint)Marshal.SizeOf(i);
    if (!GetLastInputInfo(ref i)) return -1;
    return (long)unchecked(GetTickCount() - i.dwTime);
  }
}
'@
$p = @(Get-Process | Where-Object { $_.Name -match '^(harvesta|traktor|rekordbox|serato|mixxx)' })
$session = (Get-Process -Id $PID).SessionId
$ms = [Idle]::Ms()
$mins = if ($ms -ge 0) { [math]::Floor($ms / 60000) } else { -1 }
$note = if ($session -eq 0) { ' (session 0: no input seen here; run in the user session)' } else { '' }
$db2 = @(Get-PnpDevice -PresentOnly | Where-Object { $_.FriendlyName -match 'DB2|Xone' -and $_.Class -eq 'USB' -and $_.Status -eq 'OK' }).Count -gt 0
$state = 'ACTIVE'
if ($p) { $state = 'BUSY' } elseif ($mins -ge 3 -and $session -ne 0) { $state = 'FREE' }
if ($state -eq 'FREE' -and -not $db2) {
    $state = 'DB2ABSENT'
    $log = 'C:\Claude\ArtCraft\Harvesta\runs\config-changes-20261107.txt'
    if ((Get-Content $log -Tail 1) -notmatch 'HV-041 paused: DB2 absent') { Add-Content -Path $log -Value "$(Get-Date -Format o)  HV-041 paused: DB2 absent" }
}
"{0} {1} procs=[{2}] idle_min={3} session={4}{5} db2={6}" -f (Get-Date -Format 'HH:mm:ss'), $state, (($p | ForEach-Object Name) -join ','), $mins, $session, $note, $db2
