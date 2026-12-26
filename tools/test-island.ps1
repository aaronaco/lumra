# Tries the Dynamic Island with a silent player of our own, two volume steps (put back at once) and a charger that is only
# pretended. Clicks are messages to our own window. With -Shots a picture of every state is saved there.
param([string]$Shots = '')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"
Add-Type -AssemblyName System.Windows.Forms
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -Namespace IL -Name W -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("kernel32.dll")] public static extern bool QueryProcessCycleTime(IntPtr h, out ulong c); public struct R { public int L, T, R2, B; }'
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-island-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $dir | Out-Null
$default = (Get-Content "$root\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false').Replace('player = ""', 'player = "powershell"')
$default | Set-Content "$dir\config.toml" -NoNewline
$env:MAC_SHELL_CONFIG = $dir; $bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Win { [GD.W]::FindWindow('MacShellWindow', 'mac-shell island') }
function Look { Remove-Item "$dir\island.txt" -ErrorAction SilentlyContinue; & $exe island-list; for ($i = 0; $i -lt 60 -and -not (Test-Path "$dir\island.txt"); $i++) { Start-Sleep -Milliseconds 10 }; Start-Sleep -Milliseconds 15; $h = @{}; foreach ($l in Get-Content "$dir\island.txt" -Encoding utf8) { $k, $v = $l -split '=', 2; $h[$k] = $v }; $h.b = @(([string]$h.body).Split(' ') | ForEach-Object { [int]$_ }); $h }
function Until($what, $ms = 4000) { $w = [Diagnostics.Stopwatch]::StartNew(); do { $s = Look; if (& $what $s) { return $s }; Start-Sleep -Milliseconds 40 } while ($w.ElapsedMilliseconds -lt $ms); $s }
function Send($m, $x, $y, $w = 0) { $r = New-Object IL.W+R; [void][IL.W]::GetWindowRect((Win), [ref]$r); [void][IL.W]::PostMessage((Win), $m, [IntPtr]$w, [IntPtr]((($y - $r.T) -shl 16) -bor (($x - $r.L) -band 0xffff))) }
function Click($x, $y) { foreach ($m in 0x201, 0x202) { Send $m $x $y } }
function Snap($name) { if ($Shots) { Assert-Covered 660 0 600 260 $cover; New-Item -ItemType Directory -Force $Shots | Out-Null; & "$PSScriptRoot\shot.ps1" -X 660 -Y 0 -W 600 -H 260 -Out "$Shots\$name.png" } }
$mhz = [Microsoft.Win32.Registry]::GetValue('HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\CentralProcessor\0', '~MHz', 2500)
function Used { $n = 0.0; foreach ($p in Get-Process -Name mac-shell) { $c = [uint64]0; [void][IL.W]::QueryProcessCycleTime($p.Handle, [ref]$c); $n += $c }; $n / ($mhz * 1000) }
$cover = $null; $player = $null
try {
    $cover = Start-Cover "$root\assets\folds-light.png" 70
    Start-Process $exe; Start-Sleep 3
    $s = Look; Check 'a small pill waits in the middle of the menu bar' ($s.show -eq 'Idle' -and [Math]::Abs(($s.b[0] + $s.b[2]) / 2 - 960) -le 1 -and $s.b[1] -ge 0 -and $s.b[3] -le 36) $s.body; Snap '1-idle'
    # the volume, really changed by one step of the wheel and back
    $v = [int]$s.volume; $first = $(if ($v -ge 4) { -120 } else { 120 }); Send 0x20A 960 14 ($first -shl 16)
    $s = Until { param($s) $s.show -eq 'Volume' } 1500; $was = $s.volume; Send 0x20A 960 14 (-$first -shl 16); Start-Sleep -Milliseconds 450; Snap '2-volume'; $s = Look
    Check 'it shows the volume when that changes' ($s.show -eq 'Volume' -and [int]$was -ne $v -and [int]$s.volume -eq $v) "$v, $was, then $($s.volume) again"
    & $exe island-power 64; & $exe island-power 164; Start-Sleep -Milliseconds 700; $s = Look; Snap '3-charging'; Check 'it shows the charger' ($s.show -eq 'Power')
    $s = Until { param($s) $s.show -eq 'Idle' } 9000; Check 'and gets small again' ($s.show -eq 'Idle')
    # music
    $player = Start-Process powershell.exe -ArgumentList "-NoProfile -WindowStyle Hidden -File `"$PSScriptRoot\player.ps1`" -Dir `"$dir`"" -WindowStyle Hidden -PassThru
    $s = Until { param($s) $s.show -eq 'Track' -and $s.cover -eq 'true' } 12000; Start-Sleep -Milliseconds 500; Snap '4-song'
    Check 'a new song shows its name and its cover' ($s.show -eq 'Track' -and $s.title -eq 'Glass Houses' -and $s.artist -eq 'The Quiet Ones' -and $s.cover -eq 'true') "$($s.title), $($s.artist)"
    $s = Until { param($s) $s.show -eq 'Music' -and $s.moving -eq 'false' } 5000; Snap '5-music'; Check 'then only the cover and the bars stay' ($s.show -eq 'Music')
    Start-Sleep 1; $a = Used; Start-Sleep 5; $b = Used; $m = Get-Process -Name mac-shell | Sort-Object PrivateMemorySize64 | Select-Object -Last 1
    "      processor time: {0:n2} ms per second with the bars moving. Private memory {1:n1} MB" -f (($b - $a) / 5), ($m.PrivateMemorySize64 / 1MB)
    Click 960 14; $s = Until { param($s) $s.show -eq 'Player' -and $s.moving -eq 'false' } 2000; Snap '6-player'
    Check 'a click opens the player' ($s.show -eq 'Player' -and $s.b[2] - $s.b[0] -gt 440 -and [double]$s.length -gt 180 -and [double]$s.at -gt 3) "$($s.at) of $($s.length) seconds"
    $y = $s.b[3] - 35; Click 960 $y; $p = Until { param($s) $s.playing -eq 'false' }; $t1 = $p.at; Start-Sleep -Milliseconds 700; $t2 = (Look).at; Click 960 $y; $q = Until { param($s) $s.playing -eq 'true' }
    Check 'pause and play' ($p.playing -eq 'false' -and $t1 -eq $t2 -and $q.playing -eq 'true') "stood still at $t1"
    Click (960 + 83) $y; $s = Until { param($s) $s.title -like 'A Rather*' }; Start-Sleep -Milliseconds 400; $s = Look; Snap '7-next'; Check 'the next song' ($s.title -like 'A Rather*' -and $s.show -eq 'Player' -and $s.cover -eq 'true') $s.title
    Click (960 - 83) $y; $s = Until { param($s) $s.title -like 'Glass*' }; Check 'and the one before' ($s.title -like 'Glass*')
    Click 900 40; $s = Until { param($s) $s.show -ne 'Player' } 2000; Check 'a click on the song closes the player' ($s.show -in 'Music', 'Track') $s.show
    'stop' | Set-Content "$dir\stop.txt"; $s = Until { param($s) $s.show -eq 'Idle' -and -not $s.title } 6000; Check 'without a player the small pill is back' ($s.show -eq 'Idle' -and -not $s.title)
    # a full screen, as a game has it
    $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.AutoScaleMode = 'None'; $f.BackColor = 'Black'; $f.StartPosition = 'Manual'; $f.TopMost = $true; $f.SetBounds(0, 0, 1920, 1200); $f.Show(); $f.Activate()
    $w = [Diagnostics.Stopwatch]::StartNew(); while ($w.ElapsedMilliseconds -lt 4500 -and [GD.W]::IsWindowVisible((Win))) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 }; $gone = -not [GD.W]::IsWindowVisible((Win)); $f.Close()
    $w.Restart(); while ($w.ElapsedMilliseconds -lt 4500 -and -not [GD.W]::IsWindowVisible((Win))) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 }; Check 'it hides for a full screen and comes back' ($gone -and [GD.W]::IsWindowVisible((Win)))
    $default.Replace('idle = true ', 'idle = false ') | Set-Content "$dir\config.toml" -NoNewline; $s = Until { param($s) $s.show -eq 'Gone' } 5000; $e = $s.show; $s = Until { param($s) $s.moving -eq 'false' }; Check 'the empty pill can be switched off' ($e -eq 'Gone' -and $s.b[3] - $s.b[1] -le 1) $s.body
    $default.Replace("[island]`r`nenabled = true", "[island]`r`nenabled = false").Replace("[island]`nenabled = true", "[island]`nenabled = false") | Set-Content "$dir\config.toml" -NoNewline; $s = Until { param($s) $s.on -eq 'false' } 5000; Check 'and so can all of it' ($s.on -eq 'false' -and -not [GD.W]::IsWindowVisible((Win)))
} catch { Check "stopped: $_ at line $($_.InvocationInfo.ScriptLineNumber)" $false } finally {
    'stop' | Set-Content "$dir\stop.txt"
    & $exe quit; Start-Sleep 2; if ($cover) { Stop-Process $cover -ErrorAction SilentlyContinue }
    if ($player -and -not $player.HasExited) { Stop-Process $player -ErrorAction SilentlyContinue }
}
if ($bad) { exit 1 }
'all checks passed'
