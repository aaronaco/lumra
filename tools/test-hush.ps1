# ONLY FOR A VIRTUAL MACHINE. Banners next to the real ones of Windows: its own have to stay out of sight while ours are on,
# the notifications have to stay in the list, and no setting may change. It uses the settings folder of the user, so it does
# nothing when there is one already.
$ErrorActionPreference = 'Stop'
if ((Get-CimInstance Win32_ComputerSystem).Model -ne 'VirtualBox') { 'this only runs in a virtual machine'; exit 2 }
$exe = "$(Split-Path $PSScriptRoot)\target\release\mac-shell.exe"; $dir = "$env:USERPROFILE\.config\mac-shell"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
if (Test-Path $dir) { "$dir is there already"; exit 2 }
Remove-Item Env:MAC_SHELL_CONFIG -ErrorAction SilentlyContinue
Add-Type -Namespace HU -Name W -MemberDefinition @"
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string c, string t);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder b, int n);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
[DllImport("user32.dll", EntryPoint="GetWindowLongPtrW")] public static extern IntPtr GetLong(IntPtr h, int i);
[DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
"@
$script:bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Any($class, $title) { $h = [IntPtr]::Zero; while (($h = [HU.W]::FindWindowEx([IntPtr]::Zero, $h, $class, $title)) -ne [IntPtr]::Zero) { $c = 0; [void][HU.W]::DwmGetWindowAttribute($h, 14, [ref]$c, 4); if ([HU.W]::IsWindowVisible($h) -and -not $c) { return $true } }; $false }
function Window { [HU.W]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, 'Windows.UI.Core.CoreWindow', 'New notification') }
function Ghost { $k = 0; $a = [byte]255; $f = 0; [HU.W]::GetLayeredWindowAttributes((Window), [ref]$k, [ref]$a, [ref]$f) -and $a -eq 0 }
function Look-Of { '{0:x}' -f [int64][HU.W]::GetLong((Window), -20) }
# Whether somebody can see it.
function Theirs { (Any 'Windows.UI.Core.CoreWindow' 'New notification') -and -not (Ghost) }
function Ours { Any 'MacShellWindow' 'mac-shell banner' }
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
$one = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'; $two = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\cmd.exe'; $sys = 'Windows.SystemToast.SecurityAndMaintenance'
function Toast($app, $words) {
    $x = New-Object Windows.Data.Xml.Dom.XmlDocument; $x.LoadXml("<toast><visual><binding template=`"ToastGeneric`"><text>$words</text><text>From the test.</text></binding></visual></toast>")
    $t = New-Object Windows.UI.Notifications.ToastNotification $x; $t.Tag = 'hush'; $t.Group = 'hush'; [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show($t) }
function Drop($app) { try { [Windows.UI.Notifications.ToastNotificationManager]::History.Remove('hush', 'hush', $app) } catch { } }
function In-List($app) { @([Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory($app) | Where-Object Tag -eq 'hush').Count }
# Who shows a banner in the next seconds.
function Watch-For($s) { $w = [Diagnostics.Stopwatch]::StartNew(); $a = $b = $false; while ($w.Elapsed.TotalSeconds -lt $s) { $a = $a -or (Theirs); $b = $b -or (Ours); Start-Sleep -Milliseconds 40 }; "windows=$a ours=$b" }
function Gone { $w = [Diagnostics.Stopwatch]::StartNew(); while (((Theirs) -or (Ours)) -and $w.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 100 } }
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings'
function Switch-Of($app) { $k = "$key\$app"; if (-not (Test-Path -LiteralPath $k)) { return 'no key' }; $v = (Get-Item -LiteralPath $k).GetValue('ShowBanner'); if ($null -eq $v) { 'nothing' } else { "$v" } }
function All { @(Get-ChildItem $key -Recurse -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name)=$($_.GetValue('ShowBanner'))" }) -join "`n" }
try {
    Toast $one 'Before'; $r = Watch-For 6; Check 'before: Windows shows its own banner' ($r -eq 'windows=True ours=False') $r; Drop $one; Gone
    $was = Switch-Of $one; $all = All; $look = Look-Of
    New-Item -ItemType Directory $dir | Out-Null
    $c = (Get-Content "$PSScriptRoot\..\config.default.toml" -Raw) -replace '(?m)^banners = false', 'banners = true' -replace '(?m)^hide_windows_taskbar = true', 'hide_windows_taskbar = false'; $c | Set-Content "$dir\config.toml" -NoNewline
    Start-Process $exe; Start-Sleep 9
    Check 'started: the window of Windows is a ghost' (Ghost) (Look-Of)
    Toast $one 'With ours'; $r = Watch-For 8; Check 'only our banner can be seen' ($r -eq 'windows=False ours=True') $r
    Check 'and the notification is in the list of Windows' ((In-List $one) -eq 1); Drop $one; Gone
    Toast $two 'A new app'; $r = Watch-For 8; Check 'also for an app that Windows did not know' ($r -eq 'windows=False ours=True') $r; Drop $two; Gone
    Toast $sys 'Of Windows itself'; $r = Watch-For 8; Check 'one of Windows itself, which can have buttons, keeps its banner' ($r -eq 'windows=True ours=False') $r; Drop $sys; Gone; Start-Sleep 5
    Check 'and afterwards the window is a ghost again' (Ghost)
    Get-Process ShellExperienceHost | Stop-Process -Force; Start-Sleep 4
    Toast $one 'A new window'; $r = Watch-For 8; Check 'also after that part of Windows has started anew' ($r -eq 'windows=False ours=True') "$r, window $(Window)"; Drop $one; Gone
    $kid = Get-CimInstance Win32_Process -Filter "Name='mac-shell.exe'" | Where-Object { (Get-Process -Id $_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName -eq 'mac-shell' }
    $w = [Diagnostics.Stopwatch]::StartNew(); Stop-Process -Id $kid.ProcessId -Force; while ((Ghost) -and $w.ElapsedMilliseconds -lt 3000) { }; Check 'after a crash it can be seen at once' (-not (Ghost)) "after $($w.ElapsedMilliseconds) ms"
    Start-Sleep 9; Check 'and with the new start it is a ghost again' (Ghost)
    & $exe quit; for ($i = 0; $i -lt 80 -and (Get-Process mac-shell -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
    Check 'after quitting the window is as it was' ((Look-Of) -eq $look -and -not (Ghost)) "$look, now $(Look-Of)"
    Check 'and no switch of an app has changed' ((Switch-Of $one) -eq $was -and -not @($all -split "`n" | Where-Object { $_ -and (All) -notlike "*$([WildcardPattern]::Escape($_))*" }).Count)
    Toast $one 'After'; $r = Watch-For 6; Check 'Windows shows its own banner again' ($r -eq 'windows=True ours=False') $r
} catch { Check "stopped: $_ at line $($_.InvocationInfo.ScriptLineNumber)" $false } finally {
    if (Get-Process mac-shell -ErrorAction SilentlyContinue) { & $exe quit; Start-Sleep 3 }
    Drop $one; Drop $two; Drop $sys; if ($exe -and (Test-Path $dir)) { Remove-Item $dir -Recurse -Force }
}
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
