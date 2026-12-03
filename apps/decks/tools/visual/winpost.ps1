<#
.SYNOPSIS
  Post mouse clicks / key presses straight to a process's window (works while the desktop is
  locked or the window is in the background) and save PrintWindow PNGs of every visible top-level
  window of that process (menus and pop-ups are separate windows).
.EXAMPLE
  .\tools\visual\winpost.ps1 -Process "Traktor Pro 4" -OutPrefix out\shot -Click 3552,64
#>
param(
    [Parameter(Mandatory = $true)][string]$Process,
    [Parameter(Mandatory = $true)][string]$OutPrefix,
    [int[]]$Click,      # x,y in window coordinates (top-left of the window rectangle)
    [int]$Key,          # virtual-key code
    [int]$DelayMs = 800
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class WP {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public struct RECT { public int Left, Top, Right, Bottom; }
  public static List<IntPtr> Of(uint pid) {
    var l = new List<IntPtr>();
    EnumWindows((h, _) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) l.Add(h); return true; }, IntPtr.Zero);
    return l;
  }
  public static IntPtr Pack(int x, int y) { return (IntPtr)((y << 16) | (x & 0xffff)); }
}
'@
[void][WP]::SetProcessDPIAware()
$pr = Get-Process -Name $Process | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
$main = $pr.MainWindowHandle
if ($Click) {
    $x = $Click[0]; $y = $Click[1]
    [void][WP]::PostMessage($main, 0x200, [IntPtr]::Zero, [WP]::Pack($x, $y)); Start-Sleep -Milliseconds 80
    [void][WP]::PostMessage($main, 0x201, [IntPtr]1, [WP]::Pack($x, $y)); Start-Sleep -Milliseconds 80
    [void][WP]::PostMessage($main, 0x202, [IntPtr]::Zero, [WP]::Pack($x, $y))
}
if ($Key) {
    [void][WP]::PostMessage($main, 0x100, [IntPtr]$Key, [IntPtr]1); Start-Sleep -Milliseconds 50
    [void][WP]::PostMessage($main, 0x101, [IntPtr]$Key, [IntPtr]1)
}
Start-Sleep -Milliseconds $DelayMs
$i = 0
foreach ($h in [WP]::Of([uint32]$pr.Id)) {
    $r = New-Object WP+RECT; [void][WP]::GetWindowRect($h, [ref]$r)
    $w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
    if ($w -lt 8 -or $hh -lt 8) { continue }
    $bmp = New-Object System.Drawing.Bitmap $w, $hh
    $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
    [void][WP]::PrintWindow($h, $dc, 2); $g.ReleaseHdc($dc)
    $f = "$OutPrefix-$i.png"; New-Item -ItemType Directory -Force (Split-Path -Parent $f) | Out-Null
    $bmp.Save($f, [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()
    "saved $f ${w}x${hh} at $($r.Left),$($r.Top) main=$($h -eq $main)"; $i++
}
