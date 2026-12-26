# Checks that the lock screen follows the wallpaper. Neither of them is changed: a copy with its own settings folder only
# writes down which picture it would have set.
$ErrorActionPreference = 'Stop'
$exe = "$PSScriptRoot\..\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -Namespace L -Name W -MemberDefinition @"
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
[DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint ms, out IntPtr r);
"@
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-lock-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $dir | Out-Null; $env:MAC_SHELL_CONFIG = $dir; $note = "$dir\lock.txt"; $script:bad = 0
$default = (Get-Content "$PSScriptRoot\..\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false')
function Check($name, $ok) { if (-not $ok) { $script:bad++ }; "{0}  {1}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name }
function Until($f, $ms = 3000) { for ($i = 0; $i -lt $ms / 50; $i++) { if (& $f) { return $true }; Start-Sleep -Milliseconds 50 }; $false }
# What Windows tells every window after the wallpaper changed (20 is SPI_SETDESKWALLPAPER), here only to our own.
function Tell($what) { $h = [L.W]::FindWindow('MacShellWindow', 'mac-shell main'); if ($h -eq [IntPtr]::Zero) { throw 'the window was not found' }; $r = [IntPtr]::Zero; [void][L.W]::SendMessageTimeout($h, 0x1A, [IntPtr]$what, [IntPtr]0, 2, 2000, [ref]$r) }
function Picture { (Get-Content $note -Raw).Split('|')[0] }
$now = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
function Lock-Picture { $o = powershell.exe -NoProfile -Command "[void][Windows.System.UserProfile.LockScreen, Windows.System.UserProfile, ContentType=WindowsRuntime]; [string][Windows.System.UserProfile.LockScreen]::OriginalImageFile"; "$o" }
$real = Lock-Picture
try {
    $default | Set-Content "$dir\config.toml"; Start-Process $exe
    Check 'takes the wallpaper at the start' ((Until { Test-Path $note }) -and (Picture) -eq $now)
    Start-Sleep -Milliseconds 300; $t = (Get-Item $note).LastWriteTimeUtc; Tell 20; Start-Sleep -Milliseconds 200
    Check 'the same picture is not set again' ((Get-Item $note).LastWriteTimeUtc -eq $t)
    'C:\another picture.jpg|1' | Set-Content $note -NoNewline; Tell 0; Start-Sleep -Milliseconds 200
    Check 'other changes in Windows do nothing' ((Picture) -eq 'C:\another picture.jpg')
    Tell 20; Check 'follows when the wallpaper changes' ((Until { (Picture) -eq $now }) )
    & $exe quit; [void](Until { -not (Get-Process mac-shell -ErrorAction SilentlyContinue) }); Remove-Item $note
    $default.Replace('wallpaper = true ', 'wallpaper = false') | Set-Content "$dir\config.toml"; Start-Process $exe
    [void](Until { [L.W]::FindWindow('MacShellWindow', 'mac-shell bar') -ne [IntPtr]::Zero }); Start-Sleep -Milliseconds 800; Tell 20; Start-Sleep -Milliseconds 300
    Check 'wallpaper = false leaves the lock screen alone' (-not (Test-Path $note))
    Check 'the real lock screen was not touched' ((Lock-Picture) -eq $real -and -not (Test-Path "$dir\lock.before"))
} finally { & $exe quit; [void](Until { -not (Get-Process mac-shell -ErrorAction SilentlyContinue) }); Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
