<#
  The X1 capture guide: a small window that shows one step at a time ("press LEFT PLAY once")
  and records the moment you click Next. Claude lines those moments up with the USB recording,
  so you do not have to keep time or count pauses. Space = Next.

  Started by Claude in your desktop session (see CAPTURE.md, "Guided capture").
  Writes runs\captures\<name>-markers.csv: step, unit, label, action (next / redo / back), time.
#>
param([string]$Name = ('x1-guided-' + (Get-Date -Format 'yyyyMMdd-HHmm')))

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$out = Join-Path $repo "runs\captures\$Name-markers.csv"
New-Item -ItemType Directory -Force (Split-Path $out) | Out-Null
'step,unit,label,action,utc' | Set-Content $out -Encoding ascii

function Unit-Steps([string]$u) {
    $s = @()
    $s += "On $u : hands off for a moment, then click Next."
    foreach ($half in 'LEFT', 'RIGHT') {
        foreach ($b in 'FX ON', 'FX 1', 'FX 2', 'FX 3') { $s += "$half half, FX section: press $b once." }
        foreach ($b in 'FX ASSIGN 1', 'FX ASSIGN 2') { $s += "$half half: press $b once." }
        foreach ($b in 'IN', 'OUT', 'BEAT <', 'BEAT >', 'CUE / REL', 'CUP / ABS', 'PLAY', 'SYNC') { $s += "$half half, bottom block: press $b once." }
        foreach ($b in 'BROWSE', 'LOOP') { $s += "$half half: PUSH the $b encoder down once (like a button)." }
    }
    $s += 'Centre: press SHIFT once.'
    $s += 'Centre: press HOTCUE once (HOTCUE mode on).'
    $s += 'Centre: press HOTCUE once more (HOTCUE mode off).'
    foreach ($half in 'LEFT', 'RIGHT') {
        foreach ($k in 'DRY/WET', '1', '2', '3') { $s += "$half half: turn knob $k fully LEFT, slowly fully RIGHT, then slowly fully LEFT again." }
    }
    foreach ($half in 'LEFT', 'RIGHT') {
        foreach ($k in 'BROWSE', 'LOOP') { $s += "$half half: turn the $k encoder one full turn CLOCKWISE, then one full turn ANTICLOCKWISE (do not push it)." }
    }
    $s += 'HOLD SHIFT and keep holding it. While holding: press LEFT PLAY once. Then let go of SHIFT.'
    $s += 'HOLD SHIFT and keep holding it. While holding: press LEFT SYNC once. Then let go of SHIFT.'
    $s += 'Press HOTCUE once (mode on). Then press LEFT IN once. Then LEFT OUT once. Then HOTCUE once (mode off).'
    $s | ForEach-Object { [pscustomobject]@{ Unit = $u; Text = $_ } }
}

$steps = @()
$steps += [pscustomobject]@{ Unit = '-'; Text = 'Close Traktor if it is open. Do not touch the X1s. Click Next when Claude says the recording runs.' }
$steps += [pscustomobject]@{ Unit = '-'; Text = 'Start Traktor Pro 3 (3.11.1). Wait until it is fully loaded and both X1s are lit. Then click Next.' }
$steps += Unit-Steps 'X1 number 1 (either one, put a note on it)'
$steps += Unit-Steps 'X1 number 2 (the other one)'
$steps += [pscustomobject]@{ Unit = '-'; Text = 'Lights: turn the DB2 down. Click a track in Traktor, push LEFT BROWSE on X1 number 1 to load it, press LEFT PLAY, wait 10 s, press LEFT PLAY again.' }
$steps += [pscustomobject]@{ Unit = '-'; Text = 'Close Traktor (File > Exit). Wait 5 seconds. Then click Next: you are done.' }

$form = New-Object Windows.Forms.Form
$form.Text = 'X1 capture guide'
$form.TopMost = $true
$form.Size = New-Object Drawing.Size(560, 300)
$form.StartPosition = 'Manual'
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$form.Location = New-Object Drawing.Point(($wa.Right - 580), ($wa.Top + 20))
$form.BackColor = [Drawing.Color]::FromArgb(30, 30, 30)
$form.KeyPreview = $true

$count = New-Object Windows.Forms.Label
$count.ForeColor = [Drawing.Color]::Silver
$count.Font = New-Object Drawing.Font('Segoe UI', 10)
$count.SetBounds(16, 10, 520, 22)
$form.Controls.Add($count)
$unit = New-Object Windows.Forms.Label
$unit.ForeColor = [Drawing.Color]::FromArgb(255, 160, 60)
$unit.Font = New-Object Drawing.Font('Segoe UI', 11, [Drawing.FontStyle]::Bold)
$unit.SetBounds(16, 34, 520, 24)
$form.Controls.Add($unit)
$text = New-Object Windows.Forms.Label
$text.ForeColor = [Drawing.Color]::White
$text.Font = New-Object Drawing.Font('Segoe UI', 15)
$text.SetBounds(16, 62, 520, 140)
$form.Controls.Add($text)

function Button([string]$t, [int]$x, [int]$w) {
    $b = New-Object Windows.Forms.Button
    $b.Text = $t
    $b.SetBounds($x, 212, $w, 40)
    $b.Font = New-Object Drawing.Font('Segoe UI', 11)
    $b.BackColor = [Drawing.Color]::FromArgb(60, 60, 60)
    $b.ForeColor = [Drawing.Color]::White
    $b.FlatStyle = 'Flat'
    $form.Controls.Add($b)
    $b
}
$back = Button 'Back' 16 100
$redo = Button 'Redo this step' 126 170
$next = Button 'Next (Space)' 380 156
$next.BackColor = [Drawing.Color]::FromArgb(40, 90, 160)

$script:i = 0
function Show-Step {
    $s = $steps[$script:i]
    $count.Text = "Step $($script:i + 1) of $($steps.Count)"
    $unit.Text = if ($s.Unit -eq '-') { '' } else { $s.Unit }
    $text.Text = $s.Text
    $next.Focus() | Out-Null
}
function Mark([string]$action) {
    $s = $steps[$script:i]
    $t = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fff')
    $label = $s.Text -replace '"', "'"
    "$($script:i + 1),""$($s.Unit)"",""$label"",$action,$t" | Add-Content $out -Encoding ascii
}
$next.Add_Click({
    Mark 'next'
    if ($script:i -lt $steps.Count - 1) { $script:i++; Show-Step } else { $text.Text = 'Done. Tell Claude "capture done".'; $next.Enabled = $false }
})
$redo.Add_Click({ Mark 'redo'; Show-Step })
$back.Add_Click({ Mark 'back'; if ($script:i -gt 0) { $script:i-- }; Show-Step })
$form.Add_KeyDown({ if ($_.KeyCode -eq 'Space' -and $next.Enabled) { $next.PerformClick(); $_.Handled = $true } })
Show-Step
[void]$form.ShowDialog()
