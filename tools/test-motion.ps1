# Films a window that goes into its dock icon and comes back out of it: it has to bend like a genie, start at once, turn
# round when it is clicked half way, and end where it was. Then the same with the "scale" setting, and an app that starts
# from the dock: its icon hops until the window is there. Everything runs over a cover with our own wallpaper.
# With -Hide the dock hides itself: it has to come out for the window and go away again. -Shots keeps the pictures.
param([string]$Shots = '', [switch]$Hide)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"
. "$PSScriptRoot\camera.ps1"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
if (Get-Process CalculatorApp -ErrorAction SilentlyContinue) { 'close the Calculator first'; exit 2 }
Add-Type -Namespace MO -Name W -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h); public struct R { public int L, T, Rr, B; }'
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-motion-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $dir | Out-Null; if ($Shots) { New-Item -ItemType Directory -Force $Shots | Out-Null }
(Get-Content "$root\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false').Replace('autohide = false', "autohide = $("$Hide".ToLower())") | Set-Content "$dir\config.toml" -NoNewline
$calc = 'Microsoft.WindowsCalculator_8wekyb3d8bbwe!App'; $calc | Set-Content "$dir\pins.txt"
$env:MAC_SHELL_CONFIG = $dir; $bad = 0; $torn = 0; $taken = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Ask($what) { Remove-Item "$dir\$what.txt" -ErrorAction SilentlyContinue; & $exe "$what-list"; for ($i = 0; $i -lt 60 -and -not (Test-Path "$dir\$what.txt"); $i++) { Start-Sleep -Milliseconds 10 }; Start-Sleep -Milliseconds 10; @(Get-Content "$dir\$what.txt" -Encoding utf8) }
function Genie { $h = @{}; foreach ($l in Ask genie) { $k, $v = $l -split '=', 2; $h[$k] = $v }; $h }
function Wait-Ms($t) { $w = [Diagnostics.Stopwatch]::StartNew(); while ($w.ElapsedMilliseconds -lt $t) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 8 } }
function Icon($name) { (Ask dock) -match $name | ForEach-Object { if ($_ -match 'x=(\d+)') { [int]$Matches[1] } } | Select-Object -First 1 }
function Click($x) { $r = New-Object MO.W+R; [void][MO.W]::GetWindowRect($dock, [ref]$r); $at = [IntPtr]((($r.B - $r.T - 40) -shl 16) -bor ($x - $r.L)); foreach ($k in 0x200, 0x201, 0x202) { [void][MO.W]::PostMessage($dock, $k, [IntPtr]0, $at) } }
function Leave { [void][MO.W]::PostMessage($dock, 0x2A3, [IntPtr]0, [IntPtr]0) } # the mouse goes away again
function Out-Now { [GD.W]::IsWindowVisible($dock) }
function Film($ms, $name) { $v = [Camera]::Film($ms, 820, 180, 1040, 905, $(if ($Shots) { "$Shots\$name" } else { '' })); $script:taken += $v.Count; $script:torn += @($v | Where-Object Torn).Count; if ($Shots) { "$name $($v -join '  ')" | Add-Content "$Shots\film.txt" }; , $v }
function Same($a, $b) { [Math]::Abs($a.X - $b.X) -lt 3 -and [Math]::Abs($a.Y - $b.Y) -lt 3 -and [Math]::Abs($a.Width - $b.Width) -lt 3 -and [Math]::Abs($a.Height - $b.Height) -lt 3 }
# Into the icon: seen last just above it, and on the way the lower end was in the icon while the top was still wide.
function In($v) { $m = @($v | Where-Object Wide); $e = $m[-1]; $b = @($m | Where-Object { $_.Bottom -gt 1020 -and $_.WideTop -gt 2.2 * $_.WideBottom }); $v[-1].Wide -eq 0 -and [Math]::Abs($e.X - $icon) -lt 90 -and $e.Wide -lt 250 -and $b.Count }
function Way($v) { $m = @($v | Where-Object Wide); "($($m.Count) pictures, bent $(@($m | Where-Object { $_.WideTop -gt 2.2 * $_.WideBottom }).Count), last $($m[-1]), icon $icon)" }
$cover = $null; $was = New-Object GD.W+P; [void][GD.W]::GetCursorPos([ref]$was)
try {
    $cover = Start-Cover "$root\assets\folds-dark.png" 60; [void][MO.W]::SetCursorPos(400, 500)
    Start-Process $exe; Start-Sleep 3; $dock = [Camera]::Watch = [GD.W]::FindWindow('MacShellWindow', 'mac-shell dock')
    $f = New-Object Windows.Forms.Form; $f.Text = 'test window'; $f.StartPosition = 'Manual'; $f.AutoScaleMode = 'None'; $f.BackColor = [Drawing.Color]::FromArgb(255, 220, 40); $f.SetBounds(1100, 220, 700, 500); $f.Show()
    foreach ($top in -1, -2) { [void][GD.W]::SetWindowPos($f.Handle, [IntPtr]$top, 0, 0, 0, 0, 0x13) }; $f.Activate()
    Wait-Ms 900; Assert-Covered 0 60 1900 1000 @{ Id = @($cover.Id, $PID) }
    $place = $f.Bounds; $before = Out-Now
    $icon = Icon '^(PowerShell|pwsh|Terminal)'; $f.WindowState = 'Minimized'; $v = Film 620 'button'
    Check 'its own button sends a window into its dock icon like a genie' (In $v) (Way $v)
    $last = @($v | Where-Object Wide)[-1].Ms; $gone = @($v | Where-Object { -not $_.Wide -and $_.Ms -lt $last })
    Check 'and it is never out of sight before that' ($gone.Count -eq 0) "missing at $($gone.Ms -join ', ') ms"
    if ($Hide) { $there = @($v | Where-Object Seen); Wait-Ms 900; Check 'a hidden dock comes out for it and goes away again' (-not $before -and $there.Count -gt 5 -and $there[-1].Ms -gt $(@($v | Where-Object Wide)[-1].Ms) -and -not (Out-Now)) "there from $($there[0].Ms) to $($there[-1].Ms) ms, the window until $(@($v | Where-Object Wide)[-1].Ms)"; & $exe dock-edge 1; Wait-Ms 500; $icon = Icon '^(PowerShell|pwsh|Terminal)' }
    Click $icon; $v = Film 640 'out'; $m = @($v | Where-Object Wide)
    Check 'a click on the icon brings it back out' ($f.WindowState -eq 'Normal' -and (Same $f.Bounds $place) -and $m[0].Bottom -gt 1000 -and $m[0].WideBottom -lt 300 -and $m[-1].Wide -gt 670) "first $($m[0]), last $($m[-1])"
    Check 'and to the front' ([GD.W]::GetForegroundWindow() -eq $f.Handle)
    Click $icon; $v = Film 640 'in'; $go = @($v | Where-Object { -not $_.Wide -or $_.Bottom -gt 720 })[0]
    Check 'the next click sends it in again' ((In $v) -and $f.WindowState -eq 'Minimized') (Way $v)
    Check 'and it moves at once' ($go.Ms -lt 140) "seen moving after $($go.Ms) ms"
    Click $icon; Wait-Ms 700; Click $icon; Wait-Ms 230; Click $icon; $v = Film 520 'turn'
    Check 'a click half way turns it round' ($f.WindowState -eq 'Normal' -and (Same $f.Bounds $place) -and @($v | Where-Object { -not $_.Wide }).Count -eq 0 -and $v[-1].Wide -gt 670) "$($v[0]) to $($v[-1])"
    foreach ($i in 1..7) { Click $icon; Wait-Ms 70 }; Wait-Ms 900; $s = Genie; $a = $f.WindowState; if ($a -eq 'Minimized') { Click $icon; Wait-Ms 750 }
    Check 'seven quick clicks do not confuse it' ($s.moving -eq 'false' -and $f.WindowState -eq 'Normal' -and (Same $f.Bounds $place)) "$a after them, $($f.WindowState) after one more"
    $f.WindowState = 'Maximized'; Wait-Ms 500; $big = $f.Bounds; Click $icon; Wait-Ms 750; $a = $f.WindowState; $s = Genie; Click $icon; Wait-Ms 750
    Check 'a window that fills the screen goes in and comes back as large' ($a -eq 'Minimized' -and $s.last -eq 'in' -and $f.WindowState -eq 'Maximized' -and (Same $f.Bounds $big)) "$($s.pictures) pictures in $($s.ms) ms"
    $f.WindowState = 'Normal'; Wait-Ms 500
    # without the camera, which slows everything down
    $own = @(Get-Process mac-shell | Sort-Object WorkingSet64)[-1]; $own.Refresh(); $cpu = $own.TotalProcessorTime; $all = @(); foreach ($i in 1..6) { Click $icon; Wait-Ms 640; $all += , (Genie) }; $own.Refresh()
    $ms = ($own.TotalProcessorTime - $cpu).TotalMilliseconds / 6; $n = ($all | ForEach-Object { [int]$_.pictures } | Measure-Object -Average).Average; $most = ($all | ForEach-Object { [int]$_.longest } | Measure-Object -Maximum).Maximum
    Check 'it moves smoothly' ($n -ge 18 -and $most -le 60) "$([Math]::Round($n)) pictures in $($all[0].ms) ms, the longest wait $most ms, $([Math]::Round($ms)) ms of processor time for one way"
    Check 'hardly a picture is torn' ($torn -le $taken * 0.06) "$torn of $taken"
    $c = (Get-Content "$dir\config.toml" -Raw); $c.Replace('minimize = "genie"', 'minimize = "scale" ') | Set-Content "$dir\config.toml" -NoNewline; Wait-Ms 2600
    $old = (Genie).last; if ($Hide) { & $exe dock-edge 1; Wait-Ms 500 }; Click $icon; $v = Film 420 'scale'; $m = @($v | Where-Object { $_.Wide -and $_.Wide -lt 640 })
    # One picture may show two moments of Windows' own animation at once, that happened in 1 of 8 runs.
    Check 'with the setting "scale" it shrinks in a straight line' ($f.WindowState -eq 'Minimized' -and $m.Count -ge 3 -and @($m | Where-Object { [Math]::Abs($_.WideTop - $_.WideBottom) -gt 25 }).Count -le 1) "$($m | Select-Object -Last 2)"
    $c | Set-Content "$dir\config.toml" -NoNewline; Wait-Ms 300
    if ($Hide) { & $exe dock-edge 1; Wait-Ms 500 }
    Click (Icon 'Calculator') # its first window comes from Windows
    $w = [Diagnostics.Stopwatch]::StartNew(); $hop = @(); $open = 0; $rest = 0
    while ($w.ElapsedMilliseconds -lt 9000 -and -not $rest) { $l = @((Ask dock) -match 'Calculator')[0]; if ($l -match 'hops=([\d.]+)') { $hop += [double]$Matches[1] } elseif ($hop) { $rest = $w.ElapsedMilliseconds }; if (-not $open -and $l -match 'windows=[1-9]') { $open = $w.ElapsedMilliseconds } }
    Check 'the icon of an app hops while it starts' (($hop | Measure-Object -Maximum).Maximum -gt 0.7 -and $hop.Count -gt 3) "$($hop.Count) looks, highest $(($hop | Measure-Object -Maximum).Maximum)"
    Check 'and rests once its window is there' ($open -and $rest -and $rest - $open -lt 1100) "window after $open ms, at rest after $rest ms"
    # the first of two windows that come out shortly after each other must not get lost
    $h = [GD.W]::FindWindow('ApplicationFrameWindow', 'Calculator'); Wait-Ms 2600; if ($Hide) { & $exe dock-edge 1; Wait-Ms 500 }; $a = Icon 'Calculator'; $b = Icon '^(PowerShell|pwsh|Terminal)'
    [void][MO.W]::PostMessage($h, 0x112, [IntPtr]0xF020, [IntPtr]0); Wait-Ms 900; $down = [MO.W]::IsIconic($h) -and $f.WindowState -eq 'Minimized'; Click $a; Wait-Ms 110; Click $b; Wait-Ms 900
    Check 'two apps opened right after each other both come' ($down -and -not [MO.W]::IsIconic($h) -and $f.WindowState -eq 'Normal' -and [GD.W]::GetForegroundWindow() -eq $f.Handle) "both in before: $down, Calculator $(-not [MO.W]::IsIconic($h)), test window $($f.WindowState)"
    $f.Close()
} catch { Check "stopped: $_ at line $($_.InvocationInfo.ScriptLineNumber)" $false } finally {
    [void][MO.W]::SetCursorPos($was.X, $was.Y)
    Get-Process CalculatorApp -ErrorAction SilentlyContinue | Stop-Process -ErrorAction SilentlyContinue # started above
    & $exe quit; Start-Sleep 2; if ($cover) { Stop-Process $cover -ErrorAction SilentlyContinue }
}
if ($bad) { exit 1 }
'all checks passed'
