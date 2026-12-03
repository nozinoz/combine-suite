# HV-037 trial: cycle the Xone:DB2's USB port once through its own Ploytec driver (IOCTL 0x22001c,
# PGIOCTL_CYCLE_PORT, on the "\CONTROL" interface, no input or output buffer). The effect is that
# of a quick cable pull: the DB2 leaves USB and comes back. Not read-only: run it only with the
# user's OK, never on a gig day, and never twice within 10 s (the driver has no limit of its own).
#
#   .\tools\db2\db2-portcycle.ps1          # says what it would do, does nothing
#   .\tools\db2\db2-portcycle.ps1 -Yes     # does it once, and times the DB2's leaving and return
#
# The times printed are from the call: when the call returned, when the DB2's device interface
# was gone, and when it was back. How long the audio was silent is in the playing app's own log
# (Harvesta's health log), or by ear for Traktor.
#
# Rule 7 (amended 6 Nov): no vendor request while audio plays on the DB2. Each one costs the stock
# driver an abort, a replay of its start handshake and fresh transfers, which is a dropout. So the
# script refuses to cycle while something plays on the DB2 (Traktor running, or Harvesta's newest
# health log saying it has the DB2 open), and its one db2-fwver read after the cycle is skipped if
# that has changed by then. In a trial, start playback again only after the script has ended.
param([switch]$Yes)
$ErrorActionPreference = 'Stop'

# The app's health logs: %APPDATA%\Harvesta\logs, or, until the app has moved its data folder
# there (HV-045), the folder of v0.4.7 and earlier (as app/src/datafolder.rs chooses). Looked up
# each time, as the move can happen while this runs.
function Get-HarvestaLogs {
    $new = Join-Path $env:APPDATA 'Harvesta'
    $old = Join-Path $env:APPDATA 'BakeryDJ'
    $moving = Test-Path (Join-Path $new '.move-in-progress')
    if ((Test-Path $old) -and ($moving -or -not (Test-Path $new))) { return (Join-Path $old 'logs') }
    return (Join-Path $new 'logs')
}
$path = '\\?\USB#VID_0A4A&PID_FFD2#no_serial_number#{02b63b79-8974-4752-9f02-9cd7d07df581}\CONTROL'
$guid = [guid]'02B63B79-8974-4752-9F02-9CD7D07DF581'
Add-Type @"
using System; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class PC {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern SafeFileHandle CreateFile(string n, uint a, uint s, IntPtr sa, uint d, uint f, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)]
  public static extern bool DeviceIoControl(SafeFileHandle h, uint c, IntPtr i, int il, IntPtr o, int ol, out int r, IntPtr ov);
  [DllImport("setupapi.dll", SetLastError=true)]
  public static extern IntPtr SetupDiGetClassDevs(ref Guid g, IntPtr e, IntPtr w, uint f);
  [StructLayout(LayoutKind.Sequential)] public struct IFD { public int cb; public Guid g; public int flags; public IntPtr r; }
  [DllImport("setupapi.dll", SetLastError=true)]
  public static extern bool SetupDiEnumDeviceInterfaces(IntPtr s, IntPtr i, ref Guid g, int n, ref IFD d);
  [DllImport("setupapi.dll")] public static extern bool SetupDiDestroyDeviceInfoList(IntPtr s);
  public static bool Present(Guid g) {
    IntPtr s = SetupDiGetClassDevs(ref g, IntPtr.Zero, IntPtr.Zero, 0x12);
    if (s == new IntPtr(-1)) return false;
    IFD d = new IFD(); d.cb = Marshal.SizeOf(typeof(IFD));
    bool ok = SetupDiEnumDeviceInterfaces(s, IntPtr.Zero, ref g, 0, ref d);
    SetupDiDestroyDeviceInfoList(s);
    return ok;
  }
}
"@
# Is something playing on the DB2 now? Says what, or nothing.
function Get-Db2Player {
    if (Get-Process -Name 'Traktor*' -ErrorAction SilentlyContinue) { return 'Traktor is running' }
    if (-not (Get-Process harvesta -ErrorAction SilentlyContinue)) { return $null }
    $log = Get-ChildItem (Get-HarvestaLogs) -Filter 'health-*.jsonl' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
    if (-not $log) { return 'Harvesta is running and its health log is not found' }
    $last = Get-Content $log.FullName -Tail 20 | Where-Object { $_ -match '"uptime_s"' } | Select-Object -Last 1
    if (-not $last -or $log.LastWriteTime -lt (Get-Date).AddSeconds(-5)) { return "Harvesta is running and its health log ($($log.Name)) is not current" }
    $st = $last | ConvertFrom-Json
    if ($st.connected -and $st.device -match 'Xone:DB2') { return "Harvesta plays on $($st.device)" }
    return $null
}

"DB2 on USB now: $([PC]::Present($guid))"
"Would send IOCTL 0x22001c (cycle port) to $path, with no buffers, then close the handle at once."
if (-not $Yes) { 'Nothing done. Run with -Yes to do it once.'; exit }
if (-not [PC]::Present($guid)) { throw 'the DB2 is not on USB: nothing to cycle' }
$player = Get-Db2Player
if ($player) { throw "$player`: no port cycle while audio plays on the DB2 (rule 7)" }

$sw = [Diagnostics.Stopwatch]::StartNew()
"start: $(Get-Date -Format o)"
$h = [PC]::CreateFile($path, [uint32]3221225472, [uint32]3, [IntPtr]::Zero, [uint32]3, [uint32]0, [IntPtr]::Zero)
if ($h.IsInvalid) { throw "open failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
$r = 0
$ok = [PC]::DeviceIoControl($h, 0x22001c, [IntPtr]::Zero, 0, [IntPtr]::Zero, 0, [ref]$r, [IntPtr]::Zero)
$err = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
$h.Close()
$ret = $sw.ElapsedMilliseconds
if (-not $ok) { "the driver refused: error $err (after $ret ms)"; exit 1 }
"the call returned after $ret ms"
$gone = $null
while ($sw.ElapsedMilliseconds -lt $ret + 2000) { if (-not [PC]::Present($guid)) { $gone = $sw.ElapsedMilliseconds; break }; Start-Sleep -Milliseconds 20 }
if ($gone) { "gone from USB after $gone ms" } else { 'not seen gone from USB (it may have been back before the call returned)' }
$back = $null
while ($sw.ElapsedMilliseconds -lt 15000) { if ([PC]::Present($guid)) { $back = $sw.ElapsedMilliseconds; break }; Start-Sleep -Milliseconds 20 }
if ($back) { "back on USB after $back ms" } else { 'NOT back on USB within 15 s: switch the DB2 off and on' }
if ($back) {
  # once, after the driver has started (about 1.1 s from connect to its first audio in the drill):
  # does the DB2's control endpoint answer again?
  Start-Sleep -Milliseconds 1500
  $player = Get-Db2Player
  if ($player) { "db2-fwver skipped: $player (rule 7: no vendor request while audio plays)" }
  else {
    "db2-fwver at $($sw.ElapsedMilliseconds) ms:"
    & (Join-Path $PSScriptRoot 'db2-fwver.ps1') 2>&1 | Select-Object -First 2
  }
}
"end: $(Get-Date -Format o)"
