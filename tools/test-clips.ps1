# Checks the list of what was copied. It uses the real clipboard and keyboard, so nobody should be using the PC, and puts back
# what was on the clipboard. It takes about half a minute.
param([string]$Shots = '')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\guard.ps1"
Add-Type -AssemblyName System.Windows.Forms
$exe = (Resolve-Path "$PSScriptRoot\..\target\release\mac-shell.exe").Path
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
Add-Type -Namespace T -Name W -MemberDefinition @"
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
[DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
"@
Real-Pixels
$dir = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-clips-$(Get-Date -Format yyyyMMddHHmmss)"; New-Item -ItemType Directory $dir | Out-Null
(Get-Content "$PSScriptRoot\..\config.default.toml" -Raw).Replace('hide_windows_taskbar = true', 'hide_windows_taskbar = false').Replace('clipboard = false', 'clipboard = true') | Set-Content "$dir\config.toml"
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$dir\typing.exe" "$PSScriptRoot\testapp.cs" | Out-Null
$env:MAC_SHELL_CONFIG = $dir; $script:bad = 0
function Check($name, $ok, $more = '') { if (-not $ok) { $script:bad++ }; "{0}  {1} {2}" -f ($(if ($ok) { 'PASS' } else { 'FAIL' })), $name, $more }
function Win($n) { [T.W]::FindWindow('MacShellWindow', "mac-shell $n") }
function Desk { $p = [uint32]0; [void][T.W]::GetWindowThreadProcessId((Win main), [ref]$p); $p }
function Ask($what, $file) { Remove-Item "$dir\$file" -ErrorAction SilentlyContinue; & $exe $what; for ($i = 0; $i -lt 60 -and -not ((Test-Path "$dir\$file") -and (Get-Item "$dir\$file").Length); $i++) { Start-Sleep -Milliseconds 25 }; Start-Sleep -Milliseconds 30; @(Get-Content "$dir\$file") }
function List { Ask 'search-list' 'search.txt' }
function Kept { Ask 'clipboard-list' 'clips.txt' }
function Until($what, $most = 3000) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt $most) { if (& $what) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
function Key($k) { [void][T.W]::PostMessage((Win search), 0x100, [IntPtr]$k, [IntPtr]0); Start-Sleep -Milliseconds 120 }
function Enter-Text($t) { foreach ($c in $t.ToCharArray()) { [void][T.W]::PostMessage((Win search), 0x102, [IntPtr][int]$c, [IntPtr]0) }; Start-Sleep -Milliseconds 200 }
function Press([int[]]$k) { foreach ($i in $k) { [T.W]::keybd_event($i, 0, 0, [UIntPtr]::Zero) }; [array]::Reverse($k); foreach ($i in $k) { [T.W]::keybd_event($i, 0, 2, [UIntPtr]::Zero) }; Start-Sleep -Milliseconds 500 }
function Copy-Text($t) { [Windows.Forms.Clipboard]::SetDataObject($t, $true, 10, 50); Start-Sleep -Milliseconds 250 }
function Typed { if (Test-Path "$dir\typed.txt") { Get-Content "$dir\typed.txt" -Raw } }
function To-App { [void][T.W]::SetCursorPos(200, 180); Start-Sleep -Milliseconds 100; Assert-Ours $app.Id; [T.W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [T.W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 250 }
function Shot($n) { if ($Shots) { Assert-Covered 520 120 900 700 $back; & "$PSScriptRoot\shot.ps1" -X 520 -Y 120 -W 900 -H 700 -Out "$Shots\$n.png" } }
# Everything on the clipboard, to be put back at the end.
$old = [Windows.Forms.Clipboard]::GetDataObject(); $mine = New-Object Windows.Forms.DataObject; $n = 0
if ($old) { foreach ($f in $old.GetFormats($false)) { try { $v = $old.GetData($f, $false); if ($null -ne $v) { $mine.SetData($f, $false, $v); $n++ } } catch { } } }
$back = Start-Cover -Seconds 75; $app = $null
try {
    Start-Process $exe; [void](Until { (Win search) -ne 0 } 8000); Start-Sleep 2
    $first = Desk
    Check 'the shortcut is ready' ((Get-Content "$dir\hotkey.txt" -Raw) -match 'alt\+shift\+v: ready')
    $app = Start-Process "$dir\typing.exe" -ArgumentList 'go', "`"$dir`"" -PassThru; [void]$app.WaitForInputIdle(4000); Start-Sleep -Milliseconds 500; To-App
    Copy-Text 'first apple'; Copy-Text "second`r`n   banana"; Copy-Text 'third cherry'; Copy-Text 'first apple'
    Check 'copied texts are kept once each' ((Kept)[0] -eq 'on=true count=3') (Kept)[0]
    $d = New-Object Windows.Forms.DataObject; $d.SetData('ExcludeClipboardContentFromMonitorProcessing', $false, (New-Object IO.MemoryStream (, [byte[]](1, 0, 0, 0)))); $d.SetText('secret one'); Copy-Text $d
    $d = New-Object Windows.Forms.DataObject; $d.SetData('CanIncludeInClipboardHistory', $false, (New-Object IO.MemoryStream (, [byte[]](0, 0, 0, 0)))); $d.SetText('secret two'); Copy-Text $d
    Check 'what a password manager marks is not' ((Kept)[0] -eq 'on=true count=3') (Kept)[0]
    $d = New-Object Windows.Forms.DataObject; $s = New-Object Collections.Specialized.StringCollection; [void]$s.Add("$dir\config.toml"); [void]$s.Add("$dir\hotkey.txt"); $d.SetFileDropList($s); Copy-Text $d
    Check 'files are' ((Kept)[1] -eq 'files 2') (Kept)[1]
    To-App; Press 0x12, 0x20; $l = @(List); Check 'Alt+Space opens search' ($l[0] -match 'open=true.*clips=false'); Shot 'clips-button'
    Key 0x27; $l = @(List); Check 'the right arrow shows the list' ($l[0] -match 'results=5 clips=true' -and $l[1] -like 'config.toml and 1 more*' -and $l[2] -like 'first apple |*' -and $l[4] -like 'second banana |*') ($l[1..4] -replace '\|.*' -join '/')
    Start-Sleep -Milliseconds 500; Shot 'clips-list'
    Enter-Text 'BANANA'; $l = @(List); Check 'typing finds one' ($l[0] -match 'results=1 ' -and $l[1] -like 'second banana*')
    Key 0x0D; Check 'Enter pastes it into the program from before' (Until { (Typed) -eq "second`r`n   banana" }); Check 'and the box is closed' (-not [T.W]::IsWindowVisible((Win search)))
    Press 0x12, 0x10, 0x56; $l = @(List); Check 'Alt+Shift+V opens the list at once' ($l[0] -match 'open=true.*clips=true') $l[0]
    Check 'what was used is at the top' ($l[1] -like 'second banana*') ($l[1] -replace '\|.*')
    Key 0x28; $was = $l[2] -replace ' \|.*'; Key 0x2E; $l = @(List); Check 'Delete forgets the chosen one' ($l[0] -match 'results=4 ' -and -not ($l -like "$was |*")) $was
    Key 0x08; $l = @(List); Check 'Backspace goes back to search' ($l[0] -match 'open=true.*clips=false'); Key 0x1B
    To-App; Press 0x12, 0x10, 0x56; $t = Typed; Key 0x28; Press 0x11, 0x0D; Start-Sleep -Milliseconds 600; $c = [Windows.Forms.Clipboard]::GetText()
    Check 'Ctrl+Enter only copies' ((Typed) -eq $t -and $c -in 'first apple', 'third cherry' -and -not [T.W]::IsWindowVisible((Win search))) $c
    foreach ($i in 1..30) { [Windows.Forms.Clipboard]::SetDataObject("line number $i", $true, 10, 50); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 300
    & $exe clipboard; Start-Sleep -Milliseconds 400; $n1 = [int]((Kept)[0] -replace '.*count='); 1..14 | ForEach-Object { Key 0x28 }; Shot 'clips-long'; Check 'quick copies are all there' ($n1 -ge 30) "$n1"
    Key 0x26; $k = List; 1..60 | ForEach-Object { [void][T.W]::PostMessage((Win search), 0x100, [IntPtr]0x28, [IntPtr]0) }; Key 0x1B
    & $exe clipboard; Start-Sleep -Milliseconds 300; Key 0x26; Key 0x0D; Check 'the last line clears everything' ((Kept)[0] -eq 'on=true count=0' -and @(List)[0] -match 'results=0 clips=true') (Kept)[0]; Shot 'clips-empty'; Key 0x1B
    Copy-Text 'one more'; (Get-Content "$dir\config.toml" -Raw).Replace('clipboard = true', 'clipboard = false') | Set-Content "$dir\config.toml"
    Check 'switched off, it forgets at once' (Until { (Kept)[0] -eq 'on=false count=0' } 5000); Copy-Text 'and more'; Check 'and keeps nothing' ((Kept)[0] -eq 'on=false count=0')
    $p = Get-Process -Id $first -ErrorAction SilentlyContinue; Check 'no crash happened' ([bool]$p); "      private $([math]::Round($p.PrivateMemorySize64/1MB,1)) MB"
} finally {
    & $exe quit; Start-Sleep 1; foreach ($q in $back, $app) { if ($q -and -not $q.HasExited) { Stop-Process $q -ErrorAction SilentlyContinue } }
    if ($n) { [Windows.Forms.Clipboard]::SetDataObject($mine, $true, 10, 100) } else { [Windows.Forms.Clipboard]::Clear() }
}
Check 'no process left behind' (-not (Get-Process mac-shell -ErrorAction SilentlyContinue))
if ($script:bad) { "$script:bad check(s) failed"; exit 1 } else { 'all checks passed' }
