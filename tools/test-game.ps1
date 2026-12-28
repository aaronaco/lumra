# Game mode with a made-up game: is it noticed, do the chosen programs run slower, what does the game get from it, and is
# everything as before afterwards, also after a crash. It covers the screen for about half a minute.
$ErrorActionPreference = 'Stop'; $began = Get-Date
$exe = (Resolve-Path "$PSScriptRoot\..\target\release\mac-shell.exe").Path
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -Namespace P -Name W -MemberDefinition @"
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("kernel32.dll")] public static extern bool GetProcessInformation(IntPtr h, int c, ref S s, int n);
[DllImport("kernel32.dll")] public static extern bool QueryProcessCycleTime(IntPtr h, out ulong c);
public struct S { public uint Version, Control, State; }
"@
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-game-$(Get-Date -Format yyyyMMddHHmmss)"; New-Item -ItemType Directory $dir | Out-Null
$chosen = "mstest-$PID-slow.exe"; $other = "mstest-$PID-other.exe"; $game = "mstest-$PID-play.exe"
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /optimize /target:winexe "/out:$dir\$game" "$PSScriptRoot\testgame.cs" | Out-Null
Copy-Item "$dir\$game" "$dir\$chosen"; Copy-Item "$dir\$game" "$dir\$other"
(Get-Content "$PSScriptRoot\..\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false').Replace('files = true', 'files = false').Replace('games = ""', "games = `"$game`"").Replace('slow = ""', "slow = `"$chosen / explorer.exe`"").Replace('show_cpu = false', 'show_cpu = true') | Set-Content "$dir\config.toml"
$env:MAC_SHELL_CONFIG = $dir; $script:bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Until($what, $most = 5000) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt $most) { if (& $what) { return $true }; Start-Sleep -Milliseconds 60 }; $false }
function State { Remove-Item "$dir\game.txt" -ErrorAction SilentlyContinue; & $exe game-list; [void](Until { (Test-Path "$dir\game.txt") -and (Get-Item "$dir\game.txt").Length } 1500); Get-Content "$dir\game.txt" -ErrorAction SilentlyContinue }
function How($p) { $p.Refresh(); $s = New-Object P.W+S; $s.Version = 1; [void][P.W]::GetProcessInformation($p.Handle, 4, [ref]$s, 12); "$($p.PriorityClass) $(if ($s.Control -band $s.State -band 1) { 'eco' } else { 'full' })" }
function Desk { $p = [uint32]0; [void][P.W]::GetWindowThreadProcessId([P.W]::FindWindow('MacShellWindow', 'mac-shell main'), [ref]$p); $p }
function Mode($on) { (Get-Content "$dir\config.toml" -Raw) -replace '(?m)(\[game\]\r?\nenabled = )\w+', "`${1}$on" | Set-Content "$dir\config.toml" }
function Full { Set-Content "$dir\full" ''; [void](Until { Test-Path "$dir\window.txt" }); & $exe window (Get-Content "$dir\window.txt") }
function Share { # what the game gets when it and the chosen program both want the same processor
    Set-Content "$dir\burn" ''; Start-Sleep -Milliseconds 300; $g.Refresh(); $a.Refresh(); $x = $g.TotalProcessorTime.TotalMilliseconds; $y = $a.TotalProcessorTime.TotalMilliseconds; Start-Sleep -Milliseconds 2500
    $g.Refresh(); $a.Refresh(); $x = $g.TotalProcessorTime.TotalMilliseconds - $x; $y = $a.TotalProcessorTime.TotalMilliseconds - $y; Remove-Item "$dir\burn"; Start-Sleep -Milliseconds 200; [math]::Round(100 * $x / ($x + $y)) }
function Cost { $h = (Get-Process -Id (Desk)).Handle; $x = $y = [uint64]0; [void][P.W]::QueryProcessCycleTime($h, [ref]$x); Start-Sleep 5; [void][P.W]::QueryProcessCycleTime($h, [ref]$y); [math]::Round(($y - $x) / 5e6, 1) }
$all = @(); try {
    $a = Start-Process "$dir\$chosen" $dir, 'app' -PassThru; $b = Start-Process "$dir\$other" $dir, 'quiet' -PassThru; $g = Start-Process "$dir\$game" $dir, 'game' -PassThru; $all = $a, $b, $g
    $low = Start-Process "$dir\$chosen" $dir, 'quiet' -PassThru; $all += $low; $low.PriorityClass = 'Idle'
    Start-Process $exe; [void](Until { (Desk) -ne 0 } 8000); Start-Sleep 2
    $was = How $a; Check 'nothing happens without a game' ((State) -eq 'on=False slowed=0' -or (State) -eq 'on=false slowed=0') "$was, $(State)"
    Mode false; Start-Sleep 2; Full; Start-Sleep 3; Check 'switched off it stays off, also for a game' ((State) -like 'on=false*' -and (How $a) -eq $was) (State)
    $off = Share; $costOff = Cost
    Mode true; Check 'a game is noticed' (Until { (State) -like 'on=true*' }) (State)
    Check 'the chosen program runs slower' (Until { (How $a) -eq 'BelowNormal eco' }) (How $a)
    Check 'the others do not, nor the game, nor Windows' ((How $b) -eq $was -and (How $g) -eq $was -and (Get-Process explorer | Select-Object -First 1).PriorityClass -eq 'Normal') "$(How $b), $(How $g)"
    $n = Start-Process "$dir\$chosen" $dir, 'app' -PassThru; $all += $n; Stop-Process $n # only one that runs is measured
    $on = Share; Check 'the game gets more of a processor that both want' ($on -gt $off) "$off% without game mode, $on% with it"
    $cost = Cost; "      the desktop itself: $costOff million cycles a second without game mode, $cost with it"
    $n = Start-Process "$dir\$chosen" $dir, 'app' -PassThru; $all += $n; Check 'one that starts later is slowed too' (Until { (How $n) -eq 'BelowNormal eco' } 20000) (State)
    Remove-Item "$dir\full"; $sw = [Diagnostics.Stopwatch]::StartNew(); Check 'after the game all is as before' (Until { (How $a) -eq $was -and (How $n) -eq $was }) "$(How $a) after $($sw.ElapsedMilliseconds) ms"
    Check 'also what was slow by itself' ((How $low) -like 'Idle*') (How $low); Check 'nothing is left to undo' ((Until { (State) -like 'on=false slowed=0*' }) -and (How $a) -eq $was -and -not (Test-Path "$dir\slowed.txt")) (State)
    Remove-Item "$dir\window.txt"; Full; [void](Until { (How $a) -eq 'BelowNormal eco' } 6000); $first = Desk; Stop-Process -Id $first
    Check 'a crash leaves nothing slow' (Until { (How $a) -eq $was } 900) (How $a)
    Check 'and the next copy goes on' ((Until { (Desk) -notin 0, $first } 6000) -and (Until { (How $a) -eq 'BelowNormal eco' } 8000)) (How $a)
    & $exe quit; Check 'quitting undoes it too' (Until { (How $a) -eq $was }) (How $a); Check 'nothing was closed' (-not ($a.HasExited -or $b.HasExited -or $g.HasExited))
} finally { & $exe quit; Set-Content "$dir\end" ''; Start-Sleep 1; foreach ($p in $all) { if (-not $p.HasExited) { Stop-Process $p -ErrorAction SilentlyContinue } }; Get-Process mac-shell -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe -and $_.StartTime -gt $began } | Stop-Process -ErrorAction SilentlyContinue }
Check 'no process left behind' (-not (Get-Process mac-shell -ErrorAction SilentlyContinue))
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
