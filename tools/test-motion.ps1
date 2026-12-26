# Films a window that is minimised and restored: it has to go into its dock icon and come out of it. Then starts the
# Calculator from the dock: its icon hops until the window is there. Everything runs over a cover with our own wallpaper.
# With -Hide the dock hides itself: it has to come out for the window and go away again.
param([string]$Shots = '', [switch]$Hide)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
if (Get-Process CalculatorApp -ErrorAction SilentlyContinue) { 'close the Calculator first'; exit 2 }
Add-Type -Namespace MO -Name W -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); public struct R { public int L, T, R2, B; }'
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-motion-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $dir | Out-Null
(Get-Content "$root\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false').Replace('autohide = false', "autohide = $("$Hide".ToLower())") | Set-Content "$dir\config.toml"
$calc = 'Microsoft.WindowsCalculator_8wekyb3d8bbwe!App'; $calc | Set-Content "$dir\pins.txt"
$env:MAC_SHELL_CONFIG = $dir; $bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Dock { Remove-Item "$dir\dock.txt" -ErrorAction SilentlyContinue; & $exe dock-list; for ($i = 0; $i -lt 60 -and -not (Test-Path "$dir\dock.txt"); $i++) { Start-Sleep -Milliseconds 10 }; Start-Sleep -Milliseconds 10; @(Get-Content "$dir\dock.txt" -ErrorAction SilentlyContinue) }
function Wait-Ms($t) { $w = [Diagnostics.Stopwatch]::StartNew(); while ($w.ElapsedMilliseconds -lt $t) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 10 } }
function Out-Now { [GD.W]::IsWindowVisible([GD.W]::FindWindow('MacShellWindow', 'mac-shell dock')) }
# The middle and the width of everything yellow above the dock, in each of a row of quick pictures.
function Film($ms, $name) {
    $w = [Diagnostics.Stopwatch]::StartNew(); $all = @(); $script:seen = @()
    while ($w.ElapsedMilliseconds -lt $ms) { [Windows.Forms.Application]::DoEvents(); if (Out-Now) { $script:seen += $w.ElapsedMilliseconds }; $p = New-Object Drawing.Bitmap 1920, 1200; $g = [Drawing.Graphics]::FromImage($p); $g.CopyFromScreen(0, 0, 0, 0, $p.Size); $g.Dispose(); $all += , @($w.ElapsedMilliseconds, $p) }
    $n = 0
    foreach ($a in $all) {
        $s = New-Object Drawing.Bitmap 192, 120; $g = [Drawing.Graphics]::FromImage($s); $g.InterpolationMode = 'NearestNeighbor'; $g.DrawImage($a[1], 0, 0, 192, 120); $g.Dispose(); $l = 999; $r = -1; $t = 999; $b = -1
        for ($y = 0; $y -lt 111; $y++) { for ($x = 0; $x -lt 192; $x++) { $c = $s.GetPixel($x, $y); if ($c.R -gt 215 -and $c.G -gt 180 -and $c.B -lt 90) { if ($x -lt $l) { $l = $x }; if ($x -gt $r) { $r = $x }; if ($y -lt $t) { $t = $y }; if ($y -gt $b) { $b = $y } } } }
        if ($Shots) { New-Item -ItemType Directory -Force $Shots | Out-Null; $q = New-Object Drawing.Bitmap $a[1], 640, 400; $q.Save(('{0}\{1}-{2:00}.png' -f $Shots, $name, $n)); $q.Dispose() }
        $a[1].Dispose(); $s.Dispose(); $n++
        [pscustomobject]@{ ms = $a[0]; x = [int](($l + $r) * 5); y = [int](($t + $b) * 5); wide = $(if ($r -lt 0) { 0 } else { ($r - $l + 1) * 10 }) }
    }
}
$cover = $null
try {
    $cover = Start-Cover "$root\assets\folds-dark.png" 45
    Start-Process $exe; Start-Sleep 3
    $f = New-Object Windows.Forms.Form; $f.Text = 'test window'; $f.StartPosition = 'Manual'; $f.AutoScaleMode = 'None'; $f.BackColor = [Drawing.Color]::FromArgb(255, 220, 40); $f.SetBounds(1100, 220, 700, 500); $f.Show()
    foreach ($top in -1, -2) { [void][GD.W]::SetWindowPos($f.Handle, [IntPtr]$top, 0, 0, 0, 0, 0x13) }
    Wait-Ms 900
    $mine = @{ Id = @($cover.Id, $PID) }; Assert-Covered 0 60 1900 1000 $mine
    $before = Out-Now
    $tile = (Dock) -match 'windows=[1-9]' | ForEach-Object { if ($_ -match '^(.*?) \|.* x=(\d+)') { , @($Matches[1], [int]$Matches[2]) } } | Where-Object { $_[0] -match 'PowerShell|pwsh|Terminal' }
    $to = @($tile)[0]; if ($to -is [string]) { $to = $tile }
    $f.WindowState = 'Minimized'; $v = @(Film $(if ($Hide) { 900 } else { 420 }) 'down'); $m = @($v | Where-Object wide -gt 0); $end = $m[-1]
    Check 'a minimised window shrinks towards its dock icon' ($v[-1].wide -eq 0 -and $end.wide -lt 600 -and [Math]::Abs($end.x - $to[1]) -lt [Math]::Abs(1450 - $to[1]) * 0.75 -and $end.y -gt 500) "icon $($to[0]) at $($to[1]), window from 1450,470 to $($end.x),$($end.y), $($end.wide) wide"
    if ($Hide) { Check 'a hidden dock comes out for it and goes away again' (-not $before -and $seen.Count -gt 2 -and -not (Out-Now)) "there from $($seen[0]) to $($seen[-1]) ms of the film" }
    $way = @($m | Where-Object { $_.wide -lt 690 } | ForEach-Object { [Math]::Round(($_.x - 1450) / ($_.y - 470 + 0.001), 2) }); $want = [Math]::Round(($to[1] - 1450) / (1150 - 470), 2)
    Check 'and in a straight line to it' ($way.Count -and [Math]::Abs($way[-1] - $want) -lt 0.25) "direction $($way -join ' '), to the icon $want"
    Wait-Ms 300; $f.WindowState = 'Normal'; $v = @(Film 420 'up'); $m = @($v | Where-Object wide -gt 0)
    Check 'and comes back out of it' ($m[-1].wide -gt 680 -and [Math]::Abs($m[-1].x - 1450) -lt 12 -and $m[0].wide -lt 690 -and $m[0].y -gt 500) "first seen at $($m[0].x),$($m[0].y), $($m[0].wide) wide"
    $f.Close(); $f.Dispose(); Wait-Ms 300
    if ($Hide) { & $exe dock-edge 1; Wait-Ms 600 }
    # the Calculator, started by a click on its icon
    $x = (Dock) -match 'Calculator' | ForEach-Object { if ($_ -match 'x=(\d+)') { [int]$Matches[1] } } | Select-Object -First 1
    $h = [GD.W]::FindWindow('MacShellWindow', 'mac-shell dock'); $r = New-Object MO.W+R; [void][MO.W]::GetWindowRect($h, [ref]$r); $at = [IntPtr]((($r.B - $r.T - 40) -shl 16) -bor ($x - $r.L))
    foreach ($k in 0x200, 0x201, 0x202) { [void][MO.W]::PostMessage($h, $k, [IntPtr]0, $at); Start-Sleep -Milliseconds 30 }
    $w = [Diagnostics.Stopwatch]::StartNew(); $hop = @(); $open = 0; $rest = 0
    while ($w.ElapsedMilliseconds -lt 9000 -and -not $rest) { $l = @((Dock) -match 'Calculator')[0]; if ($l -match 'hops=([\d.]+)') { $hop += [double]$Matches[1] } elseif ($hop) { $rest = $w.ElapsedMilliseconds }; if (-not $open -and $l -match 'windows=[1-9]') { $open = $w.ElapsedMilliseconds } }
    Check 'the icon of an app hops while it starts' (($hop | Measure-Object -Maximum).Maximum -gt 0.7 -and $hop.Count -gt 3) "$($hop.Count) looks, highest $(($hop | Measure-Object -Maximum).Maximum)"
    Check 'and rests once its window is there' ($open -and $rest -and $rest - $open -lt 1100) "window after $open ms, at rest after $rest ms"
} catch { Check "stopped: $_ at line $($_.InvocationInfo.ScriptLineNumber)" $false } finally {
    Get-Process CalculatorApp -ErrorAction SilentlyContinue | Stop-Process -ErrorAction SilentlyContinue # started above
    & $exe quit; Start-Sleep 2; if ($cover) { Stop-Process $cover -ErrorAction SilentlyContinue }
}
if ($bad) { exit 1 }
'all checks passed'
