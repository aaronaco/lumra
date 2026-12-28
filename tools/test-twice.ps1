# Real clicks on the menu bar of the mac-shell that is running: a title opens its panel, and a second click closes it, after
# any pause. Messages instead of clicks do not show what a click does to the window in front. It moves the mouse for about
# 20 seconds and puts it back. Every click only happens over a window of mac-shell.
param([string]$Exe = "$env:USERPROFILE\.config\mac-shell\mac-shell.exe", [string]$Dir = "$env:USERPROFILE\.config\mac-shell")
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"; Real-Pixels
Add-Type -Namespace TW -Name W -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);'
$ids = @(Get-Process mac-shell -ErrorAction SilentlyContinue | Where-Object Path -eq $Exe).Id; if (-not $ids) { 'mac-shell is not running'; exit 2 }
$script:bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Click { Assert-Ours $ids; [TW.W]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 40; [TW.W]::mouse_event(4, 0, 0, 0, 0) }
function Lines($what) { & $Exe "$what-list"; Start-Sleep -Milliseconds 150; @(Get-Content "$Dir\$(@{ bar = 'bar'; control = 'control'; notifications = 'center' }[$what]).txt") }
function Any-Open { (Lines 'bar')[0] -ne 'open=None' -or (Lines 'control')[0] -match 'open=true' -or (Lines 'notifications')[0] -match 'open=true' }
$old = New-Object GD.W+P; [void][GD.W]::GetCursorPos([ref]$old); $at = @{}
foreach ($l in Lines 'bar') { if ($l -match '^(\w+) (-?\d+) (-?\d+) (-?\d+) (-?\d+)$') { $at[$Matches[1]] = @([int](([int]$Matches[2] + [int]$Matches[4]) / 2), [int](([int]$Matches[3] + [int]$Matches[5]) / 2)) } }
try {
    if (Any-Open) { throw 'something is open already' }
    foreach ($n in 'Clock', 'Control', 'Volume', 'Logo') { foreach ($pause in 1000, 300) {
        if (-not $at[$n]) { continue }
        [void][TW.W]::SetCursorPos($at[$n][0], $at[$n][1]); Start-Sleep -Milliseconds 100
        Click; Start-Sleep -Milliseconds $pause; $a = if ($pause -gt 500) { Any-Open } else { $true }; Click; Start-Sleep -Milliseconds 350; $b = Any-Open
        Check "$n opens, and closes with a second click after $pause ms" ($a -and -not $b); if ($b) { Click; Start-Sleep -Milliseconds 400 }
    } }
} catch { Check "stopped: $_" $false } finally { [void][TW.W]::SetCursorPos($old.X, $old.Y); 'bar', 'control', 'center' | ForEach-Object { Remove-Item "$Dir\$_.txt" -ErrorAction SilentlyContinue } }
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
