# Adds Lumra to this user's Start menu, or takes it out again. Used by install.ps1 and uninstall.ps1.
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
$icon = Join-Path $Home2 'lumra.ico'
if ($Remove) {
    foreach ($f in $Link, $icon) { if (Test-Path $f) { Remove-Item $f } }
    return 'Start menu entry removed.'
}
Copy-Item "$PSScriptRoot\..\assets\lumra.ico" $icon -Force
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($Link)
$s.TargetPath = $Exe; $s.WorkingDirectory = $Home2; $s.IconLocation = "$icon,0"; $s.Description = 'Menu bar, dock and search'
$s.Save()
"Start menu entry added: $Link"
