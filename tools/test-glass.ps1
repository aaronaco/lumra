# Does the dock's glass follow what is behind it? Plain coloured windows appear behind the dock, one after the other.
# Windows sometimes goes on showing the old picture until the glass is raised, see Dock::raise.
param([int]$Times = 12)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
$cfg = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-glass-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $cfg | Out-Null
(Get-Content "$root\config.default.toml" -Raw).Replace('theme = "auto"', 'theme = "light"') | Set-Content "$cfg\config.toml"
$env:MAC_SHELL_CONFIG = $cfg
Real-Pixels
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
function Dot($x, $y) { $p = New-Object Drawing.Bitmap 1, 1; $g = [Drawing.Graphics]::FromImage($p); $g.CopyFromScreen($x, $y, 0, 0, $p.Size); $c = $p.GetPixel(0, 0); $g.Dispose(); $p.Dispose(); $c }
function Wait-Ms($t) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $t) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 } }
$colours = [Drawing.Color]::FromArgb(130, 60, 40), [Drawing.Color]::FromArgb(40, 60, 130)
# The dock's glass at this setting is the colour behind it with 15.8% of (246, 246, 250) over it, see App::tint_dock.
function Off($r, $g, $b, $k) { $w = $colours[$k]; $n = 0; foreach ($p in @($r, $w.R, 246), @($g, $w.G, 246), @($b, $w.B, 250)) { $n += [Math]::Abs($p[0] - $p[1] * 0.842 - $p[2] * 0.158) }; $n }
$good = 0; $hidden = 0; $seen = @(@(), @()); $bad = @()
try {
    Start-Process $exe; Start-Sleep 3
    $last = $null
    foreach ($i in 1..$Times) {
        $k = $i % 2; $f = New-Object Windows.Forms.Form
        $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.ShowInTaskbar = $false; $f.AutoScaleMode = 'None'; $f.BackColor = $colours[$k]
        $f.SetBounds(400, $b.Height - 200, 1120, 196); $f.Show()
        foreach ($top in -1, -2) { [void][GD.W]::SetWindowPos($f.Handle, [IntPtr]$top, 0, 0, 0, 0, 0x13) }
        Wait-Ms 600
        $s = Dot 420 ($b.Height - 190)
        if ([Math]::Abs($s.R - $colours[$k].R) + [Math]::Abs($s.B - $colours[$k].B) -gt 6) { $hidden++ }
        else { $c = Dot 960 ($b.Height - 82); $seen[$k] += , @($c.R, $c.G, $c.B) }
        if ($i -lt $Times) { $f.Close(); $f.Dispose(); Wait-Ms 120 } else { $last = $f }
    }
    # The last window stays and changes its colour. Windows tells nobody about that.
    $live = 0
    foreach ($i in 1..6) { $k = $i % 2; $last.BackColor = $colours[$k]; Wait-Ms 500; $c = Dot 960 ($b.Height - 82); if ((Off $c.R $c.G $c.B $k) -le 20) { $live++ } }
    $last.Close(); $last.Dispose()
} finally { & $exe quit; Start-Sleep 1 }
foreach ($k in 0, 1) { foreach ($c in $seen[$k]) { if ((Off $c[0] $c[1] $c[2] $k) -gt 20) { $bad += "$c over $($colours[$k].Name)" } else { $good++ } } }
$ok = $good -ge $Times * 0.7 -and -not $bad
"$(if ($ok) { 'PASS' } else { 'FAIL' })  the glass follows new windows behind it  $good of $($Times - $hidden) right, $hidden covered by another window $(($bad | Group-Object | ForEach-Object { "$($_.Count) times $($_.Name)" }) -join '; ')"
"$(if ($live -eq 6) { 'PASS' } else { 'FAIL' })  and changes inside a window  $live of 6 right"
if (-not $ok -or $live -lt 6) { exit 1 }
