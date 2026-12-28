# Adds Preview to the list "Open with" in Explorer, for this user only. -Undo takes it away again. What opens a file with a
# double-click stays as it is: only you can choose that, in Windows itself ("Open with", "Choose another app", "Always").
param([switch]$Undo)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
$Classes = 'HKCU:\Software\Classes'
$Id = 'mac-shell.preview'
$Kinds = 'png', 'jpg', 'jpeg', 'jfif', 'gif', 'bmp', 'dib', 'tif', 'tiff', 'ico', 'webp', 'heic', 'heif', 'avif', 'pdf'
$made = @(Read-Value "$Classes\$Id" 'Made' | Where-Object { $_ }) # the keys that were not there before
if ($Undo) {
    foreach ($k in $Kinds) { Remove-ItemProperty "$Classes\.$k\OpenWithProgids" $Id -ErrorAction SilentlyContinue }
    # A key that this script made goes too, but only if nothing else came into it since. The inner ones first.
    foreach ($p in $made | Sort-Object Length -Descending) {
        $i = Get-Item "$Classes\$p" -ErrorAction SilentlyContinue
        if ($i -and $i.SubKeyCount -eq 0 -and $i.ValueCount -eq 0) { Remove-Item "$Classes\$p" }
    }
    if (Test-Path "$Classes\$Id") { Remove-Item "$Classes\$Id" -Recurse }
} else {
    if (-not (Test-Path $Exe)) { throw "$Exe is not there, so run install.ps1 first" }
    if (-not (Test-Path "$Classes\$Id")) { New-Item "$Classes\$Id" | Out-Null }
    foreach ($k in $Kinds) {
        foreach ($p in ".$k", ".$k\OpenWithProgids") {
            if (Test-Path "$Classes\$p") { continue }
            $made += $p; Set-ItemProperty "$Classes\$Id" 'Made' ([string[]]$made) -Type MultiString # first the note, then the key
            New-Item "$Classes\$p" | Out-Null
        }
        Set-ItemProperty "$Classes\.$k\OpenWithProgids" $Id '' -Type String
    }
    foreach ($p in 'Application', 'DefaultIcon', 'shell\open\command') { if (-not (Test-Path "$Classes\$Id\$p")) { New-Item "$Classes\$Id\$p" -Force | Out-Null } }
    Set-Item "$Classes\$Id" 'Preview'
    Set-Item "$Classes\$Id\DefaultIcon" "`"$Exe`",0"
    Set-Item "$Classes\$Id\shell\open\command" "`"$Exe`" preview `"%1`""
    Set-ItemProperty "$Classes\$Id\Application" 'ApplicationName' 'Preview'
    Set-ItemProperty "$Classes\$Id\Application" 'ApplicationIcon' "`"$Exe`",0"
}
# Explorer reads the list again.
Add-Type -Namespace MacShell -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);'
[MacShell.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
"Preview is $(if ($Undo) { 'no longer' } else { 'now' }) in the list `"Open with`" for: $($Kinds -join ', ')"
