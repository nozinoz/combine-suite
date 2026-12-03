<#
.SYNOPSIS
  Crop a region from two PNGs and stack them (top over bottom), each scaled to the same width.
.EXAMPLE
  .\tools\visual\stack.ps1 -Top a.png -TopRect 0,160,1820,240 -Bottom b.png -BottomRect 0,140,900,225 -Out ab.png
#>
param(
    [Parameter(Mandatory = $true)][string]$Top,
    [Parameter(Mandatory = $true)][int[]]$TopRect,
    [Parameter(Mandatory = $true)][string]$Bottom,
    [Parameter(Mandatory = $true)][int[]]$BottomRect,
    [Parameter(Mandatory = $true)][string]$Out,
    [int]$Width = 1800
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
function Crop($path, $r) {
    $src = [System.Drawing.Image]::FromFile((Resolve-Path $path).Path)
    $h = [int]($r[3] * $Width / $r[2])
    $dst = New-Object System.Drawing.Bitmap -ArgumentList $Width, $h
    $g = [System.Drawing.Graphics]::FromImage($dst)
    $g.InterpolationMode = 'HighQualityBicubic'
    $to = New-Object System.Drawing.Rectangle 0, 0, $Width, $h
    $from = New-Object System.Drawing.Rectangle $r[0], $r[1], $r[2], $r[3]
    $null = $g.DrawImage($src, $to, $from, [System.Drawing.GraphicsUnit]::Pixel)
    $g.Dispose(); $src.Dispose()
    return , $dst
}
$a = Crop $Top $TopRect
$b = Crop $Bottom $BottomRect
$gap = 8
$canvas = New-Object System.Drawing.Bitmap -ArgumentList $Width, ($a.Height + $gap + $b.Height)
$g = [System.Drawing.Graphics]::FromImage($canvas)
$g.Clear([System.Drawing.Color]::White)
$g.DrawImage($a, 0, 0)
$g.DrawImage($b, 0, $a.Height + $gap)
$g.Dispose()
$full = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Out))
$canvas.Save($full, [System.Drawing.Imaging.ImageFormat]::Png)
"saved $full ($Width x $($canvas.Height))"
