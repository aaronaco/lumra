# Checks the macOS-style lock screen without locking the PC. It covers the screen for a few seconds.
# -Out saves a picture of it. -Live also lets Windows start it as a screen saver, still without a password. That needs a
# window of your own to run in, because Windows only reads your real settings.
param([string]$Out, [switch]$Live)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"
Real-Pixels
$exe = "$PSScriptRoot\..\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives -Namespace C -Name W -MemberDefinition @"
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
[DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
[DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
public struct R { public int L, T, Ri, B; }
"@
# Windows shows a screen saver on a desktop of its own. Only a new thread can go there and look.
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class There {
  [DllImport("user32.dll")] static extern IntPtr OpenInputDesktop(uint f, bool i, uint a);
  [DllImport("user32.dll")] static extern bool SetThreadDesktop(IntPtr d);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool GetUserObjectInformation(IntPtr h, int i, StringBuilder s, int n, out int need);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  // The name of the desktop in front, and what our screen is doing on it. With key it also presses a key, by a message to our screen only.
  public static string Look(bool key) {
    string o = "";
    var t = new Thread(() => {
      IntPtr d = OpenInputDesktop(0, false, 0x1FF); if (d == IntPtr.Zero) { o = "no access"; return; }
      var s = new StringBuilder(256); int n; GetUserObjectInformation(d, 2, s, 512, out n);
      if (!SetThreadDesktop(d)) { o = s + " cannot go there"; return; }
      IntPtr h = FindWindow("MacShellWindow", "mac-shell lock screen");
      o = s + (h == IntPtr.Zero ? " nothing" : (IsWindowVisible(h) ? " visible" : " hidden") + (GetForegroundWindow() == h ? " in front" : " behind"));
      if (key && h != IntPtr.Zero) PostMessage(h, 0x100, (IntPtr)0x20, (IntPtr)1);
    });
    t.Start(); t.Join(); return o;
  }
}
"@
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-curtain-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $dir | Out-Null; $env:MAC_SHELL_CONFIG = $dir; $script:bad = 0
$default = (Get-Content "$PSScriptRoot\..\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false')
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1}{2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $(if ($more) { " ($more)" }) }
function Until($f, $ms = 3000) { for ($i = 0; $i -lt $ms / 50; $i++) { if (& $f) { return $true }; Start-Sleep -Milliseconds 50 }; $false }
function Curtain { [C.W]::FindWindow('MacShellWindow', 'mac-shell lock screen') }
function Tell($m, $w, $l = 0) { [void][C.W]::PostMessage((Curtain), $m, [IntPtr]$w, [IntPtr]$l) }
function Gone { (Curtain) -eq [IntPtr]::Zero }
$key = 'HKCU:\Control Panel\Desktop'
function Saver { ('SCRNSAVE.EXE', 'ScreenSaverIsSecure', 'ScreenSaveActive', 'ScreenSaveTimeOut' | ForEach-Object { $i = Get-ItemProperty $key; if ($i.PSObject.Properties[$_]) { $i.$_ } else { '-' } }) -join '|' }
$was = Saver
try {
    $default | Set-Content "$dir\config.toml"
    $sw = [Diagnostics.Stopwatch]::StartNew(); $p = Start-Process $exe '/s' -PassThru
    Check 'the screen appears' (Until { [GD.W]::IsWindowVisible((Curtain)) }) "$($sw.ElapsedMilliseconds) ms"
    $h = Curtain; $r = New-Object C.W+R; [void][C.W]::GetWindowRect($h, [ref]$r); $m = 76, 77, 78, 79 | ForEach-Object { [C.W]::GetSystemMetrics($_) }
    Check 'it covers all screens' ($r.L -eq $m[0] -and $r.T -eq $m[1] -and $r.Ri - $r.L -eq $m[2] -and $r.B - $r.T -eq $m[3]) "$($r.Ri - $r.L) x $($r.B - $r.T)"
    Check 'above everything' ([C.W]::GetWindowLong($h, -20) -band 8)
    Start-Sleep -Milliseconds 500
    if ($Out) {
        Assert-Covered 0 0 $m[2] $m[3] $p
        Add-Type -AssemblyName System.Drawing; $b = [Drawing.Bitmap]::new($m[2], $m[3]); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save($Out); $g.Dispose(); $b.Dispose()
    }
    Tell 0x200 0 0x100010; Tell 0x100 0xAF; Tell 0x100 0x41 0x40000001; Start-Sleep -Milliseconds 400   # the mouse moves, louder, a key held down
    Check 'the mouse, the volume and a held key do not end it' (-not (Gone))
    # It draws again once a minute, so the quietest of three seconds counts.
    $c = foreach ($i in 0..3) { $p.Refresh(); $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 1 }; $ms = (1..3 | ForEach-Object { $c[$_] - $c[$_ - 1] } | Measure-Object -Minimum -Maximum)
    Check 'light while it waits' ($ms.Minimum -le 16 -and -not $p.HasExited) ("{0:n0} MB, {1:n0} to {2:n0} ms of work per second" -f ($p.PrivateMemorySize64 / 1MB), $ms.Minimum, $ms.Maximum)
    Tell 0x100 0x20 1; Check 'a key ends it' ((Until { Gone }) -and $p.WaitForExit(2000) -and (Get-Content "$dir\ended.txt") -eq 'a key')
    $p = Start-Process $exe '/s' -PassThru; [void](Until { [GD.W]::IsWindowVisible((Curtain)) }); Tell 0x201 1; Start-Sleep -Milliseconds 200
    $early = -not (Gone); Start-Sleep -Milliseconds 400; Tell 0x201 1
    Check 'a click ends it, but not the one that started it' ($early -and (Until { Gone }) -and $p.WaitForExit(2000))

    # The menu and the shortcut. A copy with its own settings folder only writes down how it would have locked.
    $note = "$dir\locked.txt"; Start-Process $exe; [void](Until { [C.W]::FindWindow('MacShellWindow', 'mac-shell bar') -ne [IntPtr]::Zero } 5000); $main = [C.W]::FindWindow('MacShellWindow', 'mac-shell main')
    $page = Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{5B0E6C52-7C1D-4F0A-9A53-1F6F0F6F7A11}' # mac-signin is on
    & $exe lock; Check "Lock Screen uses $(if ($page) { 'the sign-in page' } else { 'our screen' })" ((Until { Test-Path $note }) -and (Get-Content $note -Raw) -eq $(if ($page) { 'the sign-in page' } else { 'our own screen' }))
    Remove-Item $note; [void][C.W]::PostMessage($main, 0x312, [IntPtr]3, [IntPtr]0); Check 'so does the shortcut' ((Until { Test-Path $note }) -and "$(Get-Content "$dir\hotkey.txt")" -match 'ctrl\+alt\+q: ready')
    if ($Live) {
        & $exe lock-try; $sw = [Diagnostics.Stopwatch]::StartNew()
        Check 'Windows starts it as a screen saver, in front' (Until { $script:see = [There]::Look($false); $script:see -like '*visible in front' } 5000) "$($script:see), $($sw.ElapsedMilliseconds) ms"
        $during = Saver; Start-Sleep -Milliseconds 700
        Check 'a key ends it there too' (Until { [void][There]::Look($true); [There]::Look($false) -like 'Default nothing' })
        Check 'mac-shell saw it, and nothing was locked' ((Until { Test-Path "$dir\lock-try.txt" } 5000) -and (Get-Content "$dir\lock-try.txt" -Raw) -match 'Ok\(true\)[\s\S]*locked: false')
        Check 'the settings only held while it was there' ((Saver) -eq $was -and $during -ne $was) $during
        # Stopped half way: the next start clears up.
        & $exe lock-try; [void](Until { [There]::Look($false) -like '*visible*' } 5000); & $exe quit; Start-Sleep -Milliseconds 500; $left = Saver
        [void][There]::Look($true); [void](Until { -not (Get-Process mac-shell -ErrorAction SilentlyContinue) }); Start-Process $exe
        Check 'after being stopped half way the next start clears up' ($left -ne $was -and (Until { (Saver) -eq $was } 5000))
        [void](Until { [C.W]::FindWindow('MacShellWindow', 'mac-shell bar') -ne [IntPtr]::Zero } 5000)
    }
    & $exe quit; [void](Until { -not (Get-Process mac-shell -ErrorAction SilentlyContinue) }); Remove-Item $note
    $default.Replace('mac_style = true ', 'mac_style = false') | Set-Content "$dir\config.toml"; Start-Process $exe; [void](Until { [C.W]::FindWindow('MacShellWindow', 'mac-shell bar') -ne [IntPtr]::Zero } 5000)
    & $exe lock; Check "mac_style = false uses Windows' own" ((Until { Test-Path $note }) -and (Get-Content $note -Raw) -eq "Windows' lock screen")
    Check 'the screen saver settings are as before' ((Saver) -eq $was) $was
} finally {
    & $exe quit; if (-not (Gone)) { Tell 0x10 0 }; [void](Until { -not (Get-Process mac-shell -ErrorAction SilentlyContinue) })
    Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
}
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
