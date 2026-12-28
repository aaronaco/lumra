# Meant for a virtual machine, where it ran on 26 December 2026. While it runs, all programs of this PC find a window of
# mac-shell before the Windows taskbar, so a mistake there could take their icons away until Explorer starts again.
# It tries the icons of other programs in the menu bar with a small program of its own (this file with -Program), with real
# clicks on our own bar. With -Explorer it also ends Explorer once. With -Shots pictures of the bar are saved there.
param([string]$Shots = '', [switch]$Explorer, [switch]$NotVirtual, [string]$Program = '')
$ErrorActionPreference = 'Stop'

if ($Program) { # the small program: one icon with a menu, more of them when it is asked. It writes down what it hears
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    function Say($t) { Add-Content "$Program\said.txt" $t }
    function Picture($c) { $b = New-Object Drawing.Bitmap 16, 16; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::$c); $g.Dispose(); [Drawing.Icon]::FromHandle($b.GetHicon()) }
    function New-Icon($n, $c) { $i = New-Object Windows.Forms.NotifyIcon; $i.Icon = Picture $c; $i.Text = "Test icon $n"; $i.Visible = $true; $i }
    $first = New-Icon 1 Crimson; $more = @()
    $menu = New-Object Windows.Forms.ContextMenuStrip; [void]$menu.Items.Add('A test'); $first.ContextMenuStrip = $menu
    $menu.Add_Opened({ Say 'menu open' }); $menu.Add_Closed({ Say 'menu closed' })
    $first.Add_MouseClick({ param($s, $e) Say "click $($e.Button)" }); $first.Add_MouseDoubleClick({ param($s, $e) Say "double $($e.Button)" })
    $t = New-Object Windows.Forms.Timer; $t.Interval = 50
    $t.Add_Tick({
        if (-not (Test-Path "$Program\do.txt")) { return }
        $c = Get-Content "$Program\do.txt"; Remove-Item "$Program\do.txt"
        switch ($c) {
            'more' { $script:more = @(2..9 | ForEach-Object { New-Icon $_ SeaGreen }) }
            'fewer' { $more | ForEach-Object { $_.Dispose() }; $script:more = @() }
            'white' { $first.Icon = Picture White }
            'longer' { $first.Text = 'Test icon 1 with a longer text' }
            'hide' { $first.Visible = $false }
            'show' { $first.Visible = $true }
        }
        Say "did $c"
    }); $t.Start()
    Say 'ready'; [Windows.Forms.Application]::Run(); exit
}

$model = (Get-CimInstance Win32_ComputerSystem).Model
if ($model -notmatch 'Virtual|VMware|KVM|QEMU' -and -not $NotVirtual) { "This is not a virtual machine ($model). Try it in one first. After that, -NotVirtual runs it here."; exit 2 }
. "$PSScriptRoot\guard.ps1"
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace TT -Name W -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint b, out R c, uint d);
[DllImport("shell32.dll")] public static extern IntPtr SHAppBarMessage(uint m, ref ABD d);
[DllImport("shell32.dll", CharSet=CharSet.Unicode)] public static extern bool Shell_NotifyIcon(uint m, ref NID d);
[StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, R2, B; }
[StructLayout(LayoutKind.Sequential)] public struct ABD { public int cb; public IntPtr h; public uint cbm; public uint edge; public R rc; public IntPtr lp; }
[StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct NID { public int cb; public IntPtr h; public uint id, flags, cbm; public IntPtr icon; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string tip; public uint state, mask; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=256)] public string info; public uint version; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=64)] public string title; public uint iflags; public Guid guid; public IntPtr balloon; }
"@
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-tray-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $dir | Out-Null
$config = (Get-Content "$root\config.default.toml" -Raw) -replace '(?m)^hide_windows_taskbar = true', 'hide_windows_taskbar = false' -replace '(?m)^tray = false', 'tray = true'
function Save($t) { $t | Set-Content "$dir\config.toml" -NoNewline }
Save $config; $env:MAC_SHELL_CONFIG = $dir; $script:bad = 0
$allowed = $config -replace '(?m)^tray = true', "tray_test = true`ntray = true"
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function First { $h = [GD.W]::FindWindow('Shell_TrayWnd', [NullString]::Value); $p = [uint32]0; [void][GD.W]::GetWindowThreadProcessId($h, [ref]$p); if ($p) { (Get-Process -Id $p -ErrorAction SilentlyContinue).Name } }
function Until($what, $ms = 5000) { $w = [Diagnostics.Stopwatch]::StartNew(); do { if (& $what) { return $true }; Start-Sleep -Milliseconds 40 } while ($w.ElapsedMilliseconds -lt $ms); $false }
function Look { Remove-Item "$dir\tray.txt" -ErrorAction SilentlyContinue; & $exe tray-list; [void](Until { Test-Path "$dir\tray.txt" } 1500); Start-Sleep -Milliseconds 20; @(Get-Content "$dir\tray.txt" -Encoding utf8 -ErrorAction SilentlyContinue) }
function State { [string]@(Look)[0] }
function Mine { Look | Where-Object { $_ -like 'powershell.exe | version*' } }
function One { [string]@(Mine)[0] }
function Count { @(Mine).Count }
function Places { @(Look | Where-Object { $_ -like 'at *' }).Count }
# the middle of the first such place, as "x y", or nothing
function Spot($name) { $l = @(Look | Where-Object { $_ -like "at $name |*" })[0]; if ($l) { $a = [int[]]($l -split '\| ')[1].Split(' '); "$([int](($a[0] + $a[2]) / 2)) $([int](($a[1] + $a[3]) / 2))" } }
function Said { @(Get-Content "$dir\said.txt" -ErrorAction SilentlyContinue) }
function Do-It($c) { Set-Content "$dir\do.tmp" $c; Move-Item "$dir\do.tmp" "$dir\do.txt"; [void](Until { (Said) -contains "did $c" }); Start-Sleep -Milliseconds 250 }
function Point($p) { if (-not $p) { throw 'it is not in the bar' }; $a = [int[]]$p.Split(' '); [void][TT.W]::SetCursorPos($a[0], $a[1]) }
function Click($p, $down, $times = 1) { Point $p; Start-Sleep -Milliseconds 80; foreach ($i in 1..$times) { Assert-Ours; [TT.W]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); [TT.W]::mouse_event($down * 2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 300 }
function Area { $r = New-Object TT.W+R; [void][TT.W]::SystemParametersInfo(0x30, 0, [ref]$r, 0); "$($r.L) $($r.T) $($r.R2) $($r.B)" }
# where the taskbar is and how it is set, as any program can ask
function Taskbar { $d = New-Object TT.W+ABD; $d.cb = [Runtime.InteropServices.Marshal]::SizeOf($d); $ok = [TT.W]::SHAppBarMessage(5, [ref]$d); $s = [TT.W]::SHAppBarMessage(4, [ref]$d); "$ok $($d.edge) $($d.rc.L) $($d.rc.T) $($d.rc.R2) $($d.rc.B) $s" }
$form = New-Object Windows.Forms.Form # never shown, only the owner of one more icon
function Icon($what) { $d = New-Object TT.W+NID; $d.cb = [Runtime.InteropServices.Marshal]::SizeOf($d); $d.h = $form.Handle; $d.id = 7; $d.flags = 6; $d.icon = [Drawing.SystemIcons]::Information.Handle; $d.tip = 'Test'; [TT.W]::Shell_NotifyIcon($what, [ref]$d) } # 0 add, 1 change, 2 delete
$cover = $null; $small = $null; $added = $false; $place = New-Object GD.W+P; [void][GD.W]::GetCursorPos([ref]$place)
$wide = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
function Snap($name) { if ($Shots) { $h = 120; $x = [int]($wide / 2); Assert-Covered $x 0 ($wide - $x) $h $cover; New-Item -ItemType Directory -Force $Shots | Out-Null; & "$PSScriptRoot\shot.ps1" -X $x -Y 0 -W ($wide - $x) -H $h -Out "$Shots\$name.png" } }
try {
    if ($Shots) { $cover = Start-Cover "$root\assets\folds-dark.png" 110 }
    $was = Taskbar; $area = Area
    Check 'before: programs find Explorer' ((First) -eq 'explorer') (First)
    $small = Start-Process powershell.exe -ArgumentList "-NoProfile -STA -WindowStyle Hidden -File `"$PSCommandPath`" -Program `"$dir`"" -WindowStyle Hidden -PassThru
    Check 'the small program has its icon' (Until { (Said) -contains 'ready' } 45000)

    Start-Process $exe; Start-Sleep 3
    Check 'a test copy alone does not take the icons' ((First) -eq 'explorer' -and (Test-Path "$dir\tray-test.txt") -and (State) -like 'wanted=true allowed=false on=false*')
    Save $allowed
    Check 'with the second line it does' (Until { (First) -eq 'mac-shell' }) (State)
    Check 'and nobody sees that window' (-not [GD.W]::IsWindowVisible([GD.W]::FindWindow('Shell_TrayWnd', [NullString]::Value)))
    Check 'the icon that was there before is in our bar' (Until { (Count) -eq 1 }) (One)
    $w = [Diagnostics.Stopwatch]::StartNew(); $now = Taskbar; Check 'other programs still get the place of the taskbar' ($now -eq $was) "$now in $($w.ElapsedMilliseconds) ms"
    $a = Area; Save ($allowed -replace '(?m)^height = 28', 'height = 40'); $ok = Until { (Area) -ne $a }; $b = Area; Save $allowed; Check 'and our own bar still gets its room' ($ok -and (Until { (Area) -eq $a })) "$a, higher: $b"
    Start-Sleep 1

    # clicks, with real ones on our bar
    if (-not (Spot 'powershell.exe')) { Click (Spot 'chevron') 2 } # there are more than five others
    $p = Spot 'powershell.exe'; Point $p; Check 'its text shows after a moment' (Until { (State) -like '*tip=Some*' } 2500) (State); Snap '1-text'
    Click $p 2; Check 'a click arrives' ((Said) -contains 'click Left')
    Start-Sleep 1; Click $p 2 2; Check 'a double click, too' ((Said) -contains 'double Left')
    Start-Sleep 1; Click $p 8; $id = [uint32]0; [void](Until { (Said) -contains 'menu open' } 2000); [void][GD.W]::GetWindowThreadProcessId([GD.W]::GetForegroundWindow(), [ref]$id)
    Check 'a right-click opens its menu, in front' ((Said) -contains 'menu open' -and $id -eq $small.Id)
    Click "$([int]($wide * 0.4)) 10" 2; Check 'a click on the empty bar closes it' (Until { (Said) -contains 'menu closed' } 2000)

    # changes
    $n = One; Do-It 'white'; $m = One; Do-It 'longer'; Check 'a new picture and a new text arrive' ($n -like '*plain=false*' -and $m -like '*plain=true*' -and (One) -ne $m) (One)
    Do-It 'hide'; $n = Count; Do-It 'show'; Check 'it goes and comes' ($n -eq 0 -and (Count) -eq 1)
    Do-It 'more'; $n = Count; $rest = [int]((State) -replace '.*rest=(\d+).*', '$1'); Snap '2-many'; $k = Spot 'chevron'; $s = Places; Click $k 2; $t = Places; Snap '3-all'
    Check 'the chevron shows the others and stays where it is' ($n -eq 9 -and $rest -gt 3 -and $s -ne $t -and (Spot 'chevron') -eq $k) "$n of ours, $rest behind it, $s then $t places"
    Do-It 'fewer'; Check 'and they go again' ((Count) -eq 1)
    Save ($allowed -replace '(?m)^tray_hide = ""', 'tray_hide = "powershell.exe"'); Check 'a program can stay behind the chevron' (Until { (One) -like '*always=false*' }); Save $allowed
    [void](Until { (One) -like '*always=true*' })

    # what must stay as it was. Explorer has to know the icon of this script, which came while our window was in front
    $added = Icon 0; Check 'Explorer says yes to a new icon' $added
    & $exe quit; Check 'after quitting, programs find Explorer again' (Until { (First) -eq 'explorer' }) (First)
    Check 'and it knows that icon' ((Icon 1) -and -not (Icon 0)); [void](Until { -not (Get-Process mac-shell -ErrorAction SilentlyContinue) })
    Check 'the taskbar and the room for windows are as before' ((Taskbar) -eq $was -and (Until { (Area) -eq $area })) "$(Taskbar), $(Area)"

    # a crash, this time with the taskbar hidden
    Save ($allowed -replace '(?m)^hide_windows_taskbar = false', 'hide_windows_taskbar = true')
    Start-Process $exe; [void](Until { (First) -eq 'mac-shell' }); Start-Sleep 1
    $kid = Get-CimInstance Win32_Process -Filter "Name='mac-shell.exe'" | Where-Object { $_.CommandLine -notmatch 'icons' -and (Get-Process -Id $_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName -eq 'mac-shell' }
    Stop-Process -Id $kid.ProcessId -Force; $w.Restart(); $ok = Until { (First) -eq 'explorer' } 900; $ms = $w.ElapsedMilliseconds
    Check 'after a crash, programs find Explorer at once' ($ok -and (Icon 1)) "after $ms ms"
    Check 'and mac-shell comes back with the icons' ((Until { (First) -eq 'mac-shell' } 20000) -and (Until { (Count) -eq 1 } 15000)) (State)
    if ($Explorer) {
        $old = @(Get-Process explorer).Id; Stop-Process -Name explorer -Force
        Check 'Explorer starts again and has its taskbar' (Until { $e = @(Get-Process explorer -ErrorAction SilentlyContinue).Id; $e -and -not ($e | Where-Object { $old -contains $_ }) } 15000)
        Check 'our window is in front of the new one' (Until { (State) -like '*front=true*' } 15000); Check 'with the icon' (Until { (Count) -eq 1 } 8000)
        $added = $false # it asked nobody for this one
    }
    Stop-Process $small -Force; Check 'the icon of a program that was ended goes by itself' (Until { (Count) -eq 0 } 4000)
} catch { Check "stopped: $_ at line $($_.InvocationInfo.ScriptLineNumber)" $false } finally {
    & $exe quit; Start-Sleep 2
    if ($added) { [void](Icon 2) }; $form.Dispose()
    if ($small -and -not $small.HasExited) { Stop-Process $small -Force -ErrorAction SilentlyContinue }
    if ($cover) { Stop-Process $cover -ErrorAction SilentlyContinue }
    [void][TT.W]::SetCursorPos($place.X, $place.Y)
}
Check 'at the end programs find Explorer, and the taskbar is as before' ((First) -eq 'explorer' -and ((Taskbar) -eq $was -or $Explorer)) (Taskbar)
Remove-Item $dir -Recurse -ErrorAction SilentlyContinue
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
