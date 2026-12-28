# Tries the banners of new notifications with made-up ones only. This copy has its own settings folder, so it only writes down
# (banners.txt) what it would have changed about Windows' own banners. Clicks are messages to our own windows. The pointer
# really moves once, onto a banner and back. With -Shots pictures are saved there.
param([string]$Shots = '')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -Namespace BN -Name W -MemberDefinition @"
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
public struct R { public int L, T, R2, B; }
"@
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-banners-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $dir | Out-Null
$notes = "$dir\sample-notes.txt"; Copy-Item "$PSScriptRoot\sample-notes.txt" $notes
$off = (Get-Content "$root\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false'); $on = $off.Replace('banners = false', 'banners = true')
$on | Set-Content "$dir\config.toml" -NoNewline
$env:MAC_SHELL_CONFIG = $dir; $bad = 0; $sw = [BN.W]::GetSystemMetrics(0)
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Look {
    Remove-Item "$dir\banner.txt" -ErrorAction SilentlyContinue; & $exe banner-list
    for ($i = 0; $i -lt 60 -and -not (Test-Path "$dir\banner.txt"); $i++) { Start-Sleep -Milliseconds 10 }; Start-Sleep -Milliseconds 15
    $l = @(Get-Content "$dir\banner.txt" -ErrorAction SilentlyContinue); $h = @{ Card = @(); Cross = @() }
    foreach ($p in ([string]$l[0]).Split(' ')) { $k, $v = $p -split '='; $h[$k] = $v }
    foreach ($q in $l | Select-Object -Skip 1) { $p = $q.Split(' '); $h[$p[0]] += , @([int]$p[2], [int]$p[3], [int]$p[4], [int]$p[5], ($p[6..20] -join ' ')) }
    $h
}
function Until($what, $ms = 4000) { $w = [Diagnostics.Stopwatch]::StartNew(); do { $s = Look; if (& $what $s) { return $s }; Start-Sleep -Milliseconds 40 } while ($w.ElapsedMilliseconds -lt $ms); $s }
function Rests($n, $ms = 4000) { Until { param($s) $s.banners -eq "$n" -and $s.moving -eq 'false' } $ms }
$next = 100
# In one go, so that nobody reads half of it.
function Put($lines) { $lines | Set-Content "$dir\new.txt" -Encoding utf8; Move-Item "$dir\new.txt" $notes -Force }
# New notifications, as "app|name|title|text". Gives back the number of the last one.
function Arrive([string[]]$all) { $t = foreach ($a in $all) { $script:next++; $p = $a.Split('|'); "$next|$($p[0])|$($p[1])|0|$($p[2])|$($p[3])" }; Put (@(Get-Content $notes -Encoding utf8) + $t); $next }
function Listed($id) { [bool](Get-Content $notes | Where-Object { $_ -like "$id|*" }) }
function Windows($title) { $h = [IntPtr]::Zero; while (($h = [BN.W]::FindWindowEx([IntPtr]::Zero, $h, 'MacShellWindow', $title)) -ne [IntPtr]::Zero) { $h } }
# A message to the banner that lies at this place.
function Send($m, $x, $y, $w = 0) {
    foreach ($h in @(Windows 'mac-shell banner')) {
        $r = New-Object BN.W+R; [void][BN.W]::GetWindowRect($h, [ref]$r)
        if ($x -ge $r.L -and $x -lt $r.R2 -and $y -ge $r.T -and $y -lt $r.B) { [void][BN.W]::PostMessage($h, $m, [IntPtr]$w, [IntPtr]((($y - $r.T) -shl 16) -bor (($x - $r.L) -band 0xffff))); return }
    }
    throw "no banner at $x,$y"
}
function Snap($name) { if ($Shots) { Assert-Covered ($sw - 500) 0 500 420 $cover; New-Item -ItemType Directory -Force $Shots | Out-Null; & "$PSScriptRoot\shot.ps1" -X ($sw - 500) -Y 0 -W 500 -H 420 -Out "$Shots\$name.png" } }
# How each app would be now: the last line about it.
function Now-Is { $h = @{}; foreach ($l in @(Get-Content "$dir\banners.txt" -ErrorAction SilentlyContinue)) { $v, $a = $l -split "`t", 2; $h[$a] = $v }; $h }
function All-Are($v) { $h = Now-Is; $h.Count -gt 0 -and -not @($h.Values | Where-Object { $_ -ne $v }).Count }
$calc = 'Microsoft.WindowsCalculator_8wekyb3d8bbwe!App|Calculator'; $paint = 'Microsoft.Paint_8wekyb3d8bbwe!App|Paint'; $pad = 'Microsoft.WindowsNotepad_8wekyb3d8bbwe!App|Notepad'; $edge = 'MSEdge|Microsoft Edge'
$old = New-Object GD.W+P; [void][GD.W]::GetCursorPos([ref]$old); $cover = $null
try {
    $cover = Start-Cover "$root\assets\folds-dark.png" 110; $front = [GD.W]::GetForegroundWindow()
    Start-Process $exe; Start-Sleep 3
    $s = Until { param($s) $s.quiet -eq 'true' }
    Check 'the old notifications get no banner' ($s.on -eq 'true' -and $s.known -eq '9' -and $s.banners -eq '0' -and $s.welcome -eq 'true') "known $($s.known), welcome $($s.welcome)"
    Check 'it would switch the banners of Windows off, but not for alarms' ((All-Are '0') -and (Test-Path "$dir\banners.before") -and -not @((Now-Is).Keys -like '*Alarms*').Count) "$((Now-Is).Count) apps"
    $n = (Look).looks; Start-Sleep 5; $m = (Look).looks; # This test writes its answers into the same folder, so each of the two looks can count once.
    Check 'it does not ask Windows again while nothing happens' ([int]$m - [int]$n -le 2) "$n, then $m"
    # one
    $w = [Diagnostics.Stopwatch]::StartNew(); [void](Arrive "$calc|Sample|One line."); $s = Until { param($s) $s.banners -eq '1' }; $came = $w.ElapsedMilliseconds; $s = Rests 1; Snap '1-one'; $c = $s.Card[0]
    Check 'a new one comes at the top right' ($c -and $c[2] -le $sw -and $c[2] -gt $sw - 30 -and $c[1] -gt 28 -and $c[1] -lt 70) "after $came ms, $($c -join ' ')"
    Check 'and leaves the keyboard alone' ([GD.W]::GetForegroundWindow() -eq $front)
    $s = Until { param($s) $s.banners -eq '0' } 9000; $w.Stop(); Check 'it goes after about five seconds' ($s.banners -eq '0' -and $w.ElapsedMilliseconds - $came -gt 4500 -and $w.ElapsedMilliseconds - $came -lt 7500) "$($w.ElapsedMilliseconds - $came) ms"
    Check 'and no window stays' (-not @(Windows 'mac-shell banner').Count -and -not @(Windows 'mac-shell banners').Count)
    # many, and the mouse on them
    [void](Arrive "$edge|First|One of four.", "$calc|Second|Two of four.", "$paint|Third|This text is long enough to need a third line, so it has to be cut off with dots after the second one, whatever it goes on to say.", "$pad|Fourth|Four of four."); $s = Rests 3
    Check 'never more than three' ($s.banners -eq '3'); [void](Arrive "$paint|Fifth|The same app again."); $s = Until { param($s) @($s.Card | Where-Object { $_[4] -like 'of=2*' }).Count -eq 1 }
    Check 'the same app keeps its banner' ($s.banners -eq '3' -and $s.Card[1][4] -like 'of=2*') $s.Card[1][4]
    $c = $s.Card[1]; [void][BN.W]::SetCursorPos([int](($c[0] + $c[2]) / 2), [int](($c[1] + $c[3]) / 2)); Start-Sleep -Milliseconds 400; Assert-Ours; Snap '2-hover'; Start-Sleep 6; $s = Look
    Check 'they stay while the mouse is on one' ($s.banners -eq '3' -and $s.over -eq 'true')
    [void][BN.W]::SetCursorPos($old.X, $old.Y); $w = [Diagnostics.Stopwatch]::StartNew(); $s = Until { param($s) $s.banners -eq '0' } 8000; Check 'and go when it leaves, after what was left of their time' ($s.banners -eq '0') "$($w.ElapsedMilliseconds) ms"
    # the cross, a push to the right, and one that is cleared somewhere else
    $id = Arrive "$calc|Cross|Clear me."; $s = Rests 1; $c = $s.Cross[0]; $x = [int](($c[0] + $c[2]) / 2); $y = [int](($c[1] + $c[3]) / 2); Send 0x201 $x $y 1; Send 0x202 $x $y
    $s = Until { param($s) $s.banners -eq '0' } 2000; Start-Sleep -Milliseconds 400; Check 'the cross clears it, also in the list' ($s.banners -eq '0' -and -not (Listed $id))
    $id = Arrive "$calc|Push|Send me away."; $s = Rests 1; $c = $s.Card[0]; $x = [int](($c[0] + $c[2]) / 2); $y = [int](($c[1] + $c[3]) / 2); Send 0x201 $x $y 1; Send 0x200 ($x + 110) $y 1; Start-Sleep -Milliseconds 80; Send 0x200 ($x + 110) $y 1; Send 0x202 ($x + 110) $y
    $s = Until { param($s) $s.banners -eq '0' } 2000; Check 'a push to the right sends it away, but it stays in the list' ($s.banners -eq '0' -and (Listed $id))
    $id = Arrive "$calc|Elsewhere|Cleared in Windows."; $s = Rests 1; Put @(Get-Content $notes -Encoding utf8 | Where-Object { $_ -notlike "$id|*" }); $s = Until { param($s) $s.banners -eq '0' } 3000; Check 'one that is cleared elsewhere goes too' ($s.banners -eq '0')
    # Notification Center
    & $exe notifications; Start-Sleep -Milliseconds 700; $a = Look; [void](Arrive "$calc|Quiet|The list is open."); Start-Sleep -Milliseconds 2500; $s = Look; & $exe notifications; Start-Sleep -Milliseconds 500; Check 'none while Notification Center is open' ($a.welcome -eq 'false' -and $s.banners -eq '0' -and (Look).welcome -eq 'true')
    # off, on, and a crash
    $off | Set-Content "$dir\config.toml" -NoNewline; $s = Until { param($s) $s.on -eq 'false' }; Check 'switched off, everything would be back' ((All-Are 'nothing') -and -not (Test-Path "$dir\banners.before"))
    $on | Set-Content "$dir\config.toml" -NoNewline; $s = Until { param($s) $s.quiet -eq 'true' }; Check 'switched on again' ((All-Are '0') -and $s.banners -eq '0')
    $h = @(Windows 'mac-shell main')[0]; if (-not (Test-Ours $h)) { throw 'the running copy is not ours' }
    $id = [uint32]0; [void][GD.W]::GetWindowThreadProcessId($h, [ref]$id); $n = @(Get-Content "$dir\banners.txt").Count; Stop-Process -Id $id -Force; Start-Sleep 4
    $s = Until { param($s) $s.quiet -eq 'true' }; $l = @(Get-Content "$dir\banners.txt" | Select-Object -Skip $n); $k = $l.Count / 2
    Check 'after a crash everything would be back at once, and off again with the new start' ($k -ge 1 -and -not @($l[0..($k - 1)] -notlike "nothing`t*").Count -and -not @($l[$k..($l.Count - 1)] -notlike "0`t*").Count -and $s.banners -eq '0') "$($l.Count) lines"
    & $exe quit; Start-Sleep 2; Check 'and back when it quits' ((All-Are 'nothing') -and -not (Test-Path "$dir\banners.before") -and -not (Get-Process mac-shell -ErrorAction SilentlyContinue))
} catch { Check "stopped: $_ at line $($_.InvocationInfo.ScriptLineNumber)" $false } finally {
    [void][BN.W]::SetCursorPos($old.X, $old.Y)
    if (Get-Process mac-shell -ErrorAction SilentlyContinue) { & $exe quit; Start-Sleep 2 }
    if ($cover) { Stop-Process $cover -ErrorAction SilentlyContinue }
}
if ($bad) { exit 1 }
'all checks passed'
