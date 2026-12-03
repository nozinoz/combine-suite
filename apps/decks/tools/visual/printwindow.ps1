<#
.SYNOPSIS
  Save a PNG of one process's main window with PrintWindow (PW_RENDERFULLCONTENT), so windows
  covered by others are captured too. Optional -Click x,y and -Key send input to the window first.
.EXAMPLE
  .\tools\visual\printwindow.ps1 -Out shot.png -Process "Traktor Pro 4"
#>
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [Parameter(Mandatory = $true)][string]$Process,
    [int[]]$Click,
    [string]$Keys,
    [int]$DelayMs = 600
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class PW {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
  public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[void][PW]::SetProcessDPIAware()
$p = Get-Process -Name $Process -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
$h = $p.MainWindowHandle
$r = New-Object PW+RECT
[void][PW]::GetWindowRect($h, [ref]$r)
if ($Click -or $Keys) {
    [void][PW]::SetForegroundWindow($h); Start-Sleep -Milliseconds 200
    if ($Click) {
        [void][PW]::SetCursorPos($r.Left + $Click[0], $r.Top + $Click[1]); Start-Sleep -Milliseconds 100
        [PW]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [PW]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    }
    if ($Keys) { [System.Windows.Forms.SendKeys]::SendWait($Keys) }
    Start-Sleep -Milliseconds $DelayMs
}
$w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$dc = $g.GetHdc()
[void][PW]::PrintWindow($h, $dc, 2)
$g.ReleaseHdc($dc)
New-Item -ItemType Directory -Force (Split-Path -Parent $Out) | Out-Null
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"saved $Out (${w}x${hh}) window at $($r.Left),$($r.Top)"
