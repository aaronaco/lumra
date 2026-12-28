# How game mode finds out what is a game: by the files beside it, and by asking once. Made-up programs cover the screen for a
# few seconds each. No real mouse and no keys.
param([string]$Shots = '')
$ErrorActionPreference = 'Stop'; $began = Get-Date
. "$PSScriptRoot\guard.ps1"
$exe = (Resolve-Path "$PSScriptRoot\..\target\release\mac-shell.exe").Path
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -Namespace K -Name W -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
public struct R { public int L, T, X, B; }
"@
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-kinds-$(Get-Date -Format yyyyMMddHHmmss)"; $known, $one, $two = 'known', 'one', 'two' | ForEach-Object { "$dir\$_" }
New-Item -ItemType Directory $known, $one, $two | Out-Null; Set-Content "$known\steam_api64.dll" 'an empty stand-in'
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /optimize /target:winexe "/out:$known\kinds-known.exe" "$PSScriptRoot\testgame.cs" | Out-Null
Copy-Item "$known\kinds-known.exe" "$one\kinds-one.exe"; Copy-Item "$known\kinds-known.exe" "$two\kinds-two.exe"
(Get-Content "$PSScriptRoot\..\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false').Replace('files = true', 'files = false').Replace('ask_after = 60', 'ask_after = 4 ') | Set-Content "$dir\config.toml"
$env:MAC_SHELL_CONFIG = $dir; $script:bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Until($what, $most = 5000) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt $most) { if (& $what) { return $true }; Start-Sleep -Milliseconds 80 }; $false }
function Told($cmd, $file) { Remove-Item "$dir\$file" -ErrorAction SilentlyContinue; & $exe $cmd; [void](Until { (Test-Path "$dir\$file") -and (Get-Item "$dir\$file").Length } 1500); @(Get-Content "$dir\$file" -ErrorAction SilentlyContinue) }
function On { (Told 'game-list' 'game.txt') -match '^on=true' }
function Quiz { Told 'quiz-list' 'quiz.txt' }
function Win { [GD.W]::FindWindow('MacShellWindow', 'mac-shell quiz') }
function Full($d, $seconds) { Remove-Item "$d\window.txt" -ErrorAction SilentlyContinue; Set-Content "$d\full" ''; [void](Until { Test-Path "$d\window.txt" }); & $exe window (Get-Content "$d\window.txt"); Start-Sleep -Milliseconds ($seconds * 1000) }
function Leave($d) { Remove-Item "$d\full" }
function Answer($which) { $at = (@(Quiz) -match "^$which=")[0] -replace '^\w+=' -split ' '; $r = New-Object K.W+R; [void][K.W]::GetWindowRect((Win), [ref]$r); $l = [IntPtr]((([int]$at[1] - $r.T) -shl 16) -bor ([int]$at[0] - $r.L)); foreach ($m in 0x200, 0x201, 0x202) { [void][K.W]::PostMessage((Win), $m, [IntPtr]0, $l) }; Start-Sleep -Milliseconds 300 }
$all = @(); $cover = $null; try {
    if ($Shots) { New-Item -ItemType Directory -Force $Shots | Out-Null; $cover = Start-Cover "$PSScriptRoot\..\assets\folds-dark.png" 60 }
    $all = @((Start-Process "$known\kinds-known.exe" "`"$known`"", 'game' -PassThru), (Start-Process "$one\kinds-one.exe" "`"$one`"", 'game' -PassThru), (Start-Process "$two\kinds-two.exe" "`"$two`"", 'game' -PassThru))
    Start-Process $exe; Start-Sleep 3
    Full $known 1; Check 'a program with a file of a game beside it is a game' (Until { On }); Start-Sleep 2; Leave $known; [void](Until { -not (On) }); Start-Sleep 2; Check 'and nobody is asked about it' (@(Quiz)[0] -eq 'open=false')
    Full $one 1; Leave $one; Start-Sleep 3; Check 'no question after a short look' (@(Quiz)[0] -eq 'open=false')
    Full $one 7; Check 'one that nobody knows is no game yet' (-not (On)); Check 'it is not asked about while it has the screen' (@(Quiz)[0] -eq 'open=false')
    Leave $one; Check 'but afterwards' (Until { @(Quiz)[1] -eq 'file=kinds-one.exe' }) @(Quiz)[1]; $front = [GD.W]::GetForegroundWindow(); Check 'without taking the keyboard' ($front -ne (Win))
    if ($Shots) { $r = New-Object K.W+R; [void][K.W]::GetWindowRect((Win), [ref]$r); $x = $r.L - 60; $w = 1920 - $x; Assert-Covered $x 0 $w 260 $cover; & "$PSScriptRoot\shot.ps1" -X $x -Y 0 -W $w -H 260 -Out "$Shots\quiz.png" }
    Answer 'yes'; Check 'yes is remembered' ((Get-Content "$dir\config.toml" -Raw) -match '(?m)^games = "kinds-one\.exe"') ; Check 'and the question goes' (@(Quiz)[0] -eq 'open=false')
    Full $one 1; Check 'so it is a game the next time' (Until { On }); Leave $one; [void](Until { -not (On) })
    Full $two 7; Leave $two; [void](Until { @(Quiz)[1] -eq 'file=kinds-two.exe' }); Answer 'no'; Check 'no is remembered too' ((Get-Content "$dir\config.toml" -Raw) -match '(?m)^not_games = "kinds-two\.exe"')
    Full $two 7; $on = On; Leave $two; Start-Sleep 3; Check 'it is no game, and is not asked about again' (-not $on -and @(Quiz)[0] -eq 'open=false')
} finally { & $exe quit; foreach ($d in $known, $one, $two) { Set-Content "$d\end" '' }; Start-Sleep 1; foreach ($p in @($all) + $cover) { if ($p -and -not $p.HasExited) { Stop-Process $p -ErrorAction SilentlyContinue } }; Get-Process mac-shell -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe -and $_.StartTime -gt $began } | Stop-Process -ErrorAction SilentlyContinue }
Check 'no process left behind' (-not (Get-Process mac-shell -ErrorAction SilentlyContinue))
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
