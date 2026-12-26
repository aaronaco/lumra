# Sends windows of real programs into the dock and back out: a store app, File Explorer, a browser, an Electron app, Paint and
# a console. They are started for this with empty profiles and closed again. Programs that are already open are left out.
param([string]$Shots = '')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"; . "$PSScriptRoot\camera.ps1"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -Namespace TA -Name W -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
public delegate bool Each(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(Each e, IntPtr l);
public static System.Collections.Generic.List<IntPtr> All() { var v = new System.Collections.Generic.List<IntPtr>(); EnumWindows((h, l) => { v.Add(h); return true; }, IntPtr.Zero); return v; }
public struct R { public int L, T, Rr, B; }
"@
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-apps-$(Get-Date -Format yyyyMMddHHmmss)"; New-Item -ItemType Directory $dir, "$dir\edge", "$dir\code" | Out-Null; if ($Shots) { New-Item -ItemType Directory -Force $Shots | Out-Null }
(Get-Content "$root\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false') | Set-Content "$dir\config.toml" -NoNewline
$env:MAC_SHELL_CONFIG = $dir; $bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Ask($what) { Remove-Item "$dir\$what.txt" -ErrorAction SilentlyContinue; & $exe "$what-list"; for ($i = 0; $i -lt 60 -and -not (Test-Path "$dir\$what.txt"); $i++) { Start-Sleep -Milliseconds 10 }; Start-Sleep -Milliseconds 10; @(Get-Content "$dir\$what.txt" -Encoding utf8) }
function Genie { $h = @{}; foreach ($l in Ask genie) { $k, $v = $l -split '=', 2; $h[$k] = $v }; $h }
function Place($h) { $r = New-Object TA.W+R; [void][TA.W]::GetWindowRect($h, [ref]$r); "$($r.L),$($r.T) $($r.Rr),$($r.B)" }
function Class($h) { $s = New-Object Text.StringBuilder 99; [void][TA.W]::GetClassName($h, $s, 99); "$s" }
function Owner($h) { $p = [uint32]0; [void][GD.W]::GetWindowThreadProcessId($h, [ref]$p); [int]$p }
$code = @("$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe", "$env:ProgramFiles\Microsoft VS Code\Code.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$apps = @(
    @{ Name = 'Calculator (store app)'; Tile = '^Calculator'; Class = 'ApplicationFrameWindow'; Busy = 'CalculatorApp'; Run = { Start-Process 'shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App' } }
    @{ Name = 'File Explorer'; Tile = '^File Explorer'; Class = 'CabinetWClass'; Run = { Start-Process explorer.exe 'C:\Windows\Web' } }
    @{ Name = 'Edge (browser)'; Tile = 'Edge'; Class = 'Chrome_WidgetWin_1'; Run = { Start-Process $edge "--user-data-dir=`"$dir\edge`" --no-first-run --no-default-browser-check --disable-sync --new-window about:blank" } }
    @{ Name = 'VS Code (Electron)'; Tile = 'Code'; Class = 'Chrome_WidgetWin_1'; Need = $code; Run = { Start-Process $code "--user-data-dir=`"$dir\code`" --extensions-dir=`"$dir\code\ext`" --disable-telemetry --skip-welcome -n" } }
    @{ Name = 'Paint'; Tile = '^Paint'; Class = 'MSPaintApp'; Busy = 'mspaint'; Run = { Start-Process mspaint } }
    @{ Name = 'a console'; Tile = 'Command Prompt|Console|cmd'; Class = 'ConsoleWindowClass'; Run = { Start-Process conhost.exe 'cmd.exe /k title test' } }
)
$cover = $null; $began = Get-Date; $mine = @(); $was = New-Object GD.W+P; [void][GD.W]::GetCursorPos([ref]$was)
try {
    $cover = Start-Cover "$root\assets\folds-dark.png" 100; [void][TA.W]::SetCursorPos(100, 500)
    Start-Process $exe; Start-Sleep 3; $dock = [GD.W]::FindWindow('MacShellWindow', 'mac-shell dock'); $n = 0
    foreach ($a in $apps) {
        $n++; if ($a.Contains('Need') -and -not $a.Need) { "      $($a.Name) is not installed, left out"; continue }
        if ($a.Busy -and (Get-Process $a.Busy -ErrorAction SilentlyContinue)) { "      $($a.Name) is already open, left out"; continue }
        $old = [TA.W]::All(); & $a.Run; $h = [IntPtr]0; $w = [Diagnostics.Stopwatch]::StartNew()
        while ($h -eq [IntPtr]0 -and $w.ElapsedMilliseconds -lt 9000) { Start-Sleep -Milliseconds 150; foreach ($x in [TA.W]::All()) { if (-not $old.Contains($x) -and [GD.W]::IsWindowVisible($x) -and (Class $x) -eq $a.Class) { $h = $x; break } } }
        if ($h -eq [IntPtr]0) { Check "$($a.Name) opened" $false; continue }
        if ($a.Class -like 'Chrome*' -and (Get-Process -Id (Owner $h)).StartTime -lt $began) { "      $($a.Name): that window is not from this test, left alone"; continue }
        $mine += $h; Start-Sleep -Milliseconds 1500
        [void][TA.W]::ShowWindow($h, 1); [void][GD.W]::SetWindowPos($h, [IntPtr](-1), 380, 130, 1100, 720, 0x10); [void][GD.W]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x13); Start-Sleep -Milliseconds 700
        Assert-Covered 0 60 1900 1000 @{ Id = @($cover.Id, (Owner $h)) }
        $at = Place $h; $save = if ($Shots) { "$Shots\$n" } else { '' }
        [void][TA.W]::PostMessage($h, 0x112, [IntPtr]0xF020, [IntPtr]0); if ($save) { [void][Camera]::Film(560, 0, 40, 1920, 1160, "$save-in") } else { Start-Sleep -Milliseconds 700 }
        $g = Genie; $in = $g.last -eq 'in' -and [int]$g.pictures -gt 12 -and [TA.W]::IsIconic($h); $g1 = $g
        $tile = @((Ask dock) -match $a.Tile -match 'windows=1\b')[0]
        # A click on the icon goes to another window of the same program when there are more, and those are not ours.
        if (-not $tile) { & $exe window "$h" } else { $x = if ($tile -match 'x=(\d+)') { [int]$Matches[1] }; $r = New-Object TA.W+R; [void][TA.W]::GetWindowRect($dock, [ref]$r); $l = [IntPtr]((($r.B - $r.T - 40) -shl 16) -bor ($x - $r.L)); foreach ($k in 0x200, 0x201, 0x202) { [void][TA.W]::PostMessage($dock, $k, [IntPtr]0, $l) } }
        if ($save) { [void][Camera]::Film(620, 0, 40, 1920, 1160, "$save-out") } else { Start-Sleep -Milliseconds 800 }; Start-Sleep -Milliseconds 250
        $g = Genie; Check "$($a.Name) goes in and comes back" ($in -and $g.last -eq 'back' -and [int]$g.pictures -gt 12 -and -not [TA.W]::IsIconic($h) -and (Place $h) -eq $at -and [GD.W]::GetForegroundWindow() -eq $h) "$($g1.pictures) and $($g.pictures) pictures, longest wait $($g1.longest) and $($g.longest) ms, at the same place$(if (-not $tile) { ', brought back by itself because other windows of it are open' })"
        [void][TA.W]::PostMessage($h, 0x10, [IntPtr]0, [IntPtr]0); Start-Sleep -Milliseconds 500
    }
} catch { Check "stopped: $_ at line $($_.InvocationInfo.ScriptLineNumber)" $false } finally {
    foreach ($h in $mine) { [void][TA.W]::PostMessage($h, 0x10, [IntPtr]0, [IntPtr]0) } # only windows that were opened above
    [void][TA.W]::SetCursorPos($was.X, $was.Y); & $exe quit; Start-Sleep 2; if ($cover) { Stop-Process $cover -ErrorAction SilentlyContinue }
    Remove-Item "$dir\edge", "$dir\code" -Recurse -Force -ErrorAction SilentlyContinue
}
if ($bad) { exit 1 }
'all checks passed'
