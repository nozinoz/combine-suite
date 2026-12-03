<#
.SYNOPSIS
  Save a full-resolution PNG of the primary screen, or of one app's main window.
.EXAMPLE
  .\tools\visual\capture.ps1 -Out reference\visual\traktor-4.4.1\01-main.png -Process "Traktor Pro 4"
#>
param(
    [Parameter(Mandatory = $true)][string]$Out,
    # Crop to this process's main window (its bounds as Windows reports them).
    [string]$Process
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[void][Win]::SetProcessDPIAware()
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$rect = New-Object System.Drawing.Rectangle $b.X, $b.Y, $b.Width, $b.Height
if ($Process) {
    $p = Get-Process -Name $Process -ErrorAction Stop | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    $r = New-Object Win+RECT
    [void][Win]::GetWindowRect($p.MainWindowHandle, [ref]$r)
    $rect = New-Object System.Drawing.Rectangle $r.Left, $r.Top, ($r.Right - $r.Left), ($r.Bottom - $r.Top)
    $rect = [System.Drawing.Rectangle]::Intersect($rect, (New-Object System.Drawing.Rectangle $b.X, $b.Y, $b.Width, $b.Height))
}
$bmp = New-Object System.Drawing.Bitmap $rect.Width, $rect.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($rect.Location, [System.Drawing.Point]::Empty, $rect.Size)
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"saved $Out ($($rect.Width)x$($rect.Height))"
