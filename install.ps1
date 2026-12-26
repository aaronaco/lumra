# Installs mac-shell for this user: copies it, starts it with Windows, adds it to the Start menu, sets the wallpaper,
# quiets Windows' ads and stops Windows from holding back the programs that start with it.
# Everything it changes is written to before.json first. uninstall.ps1 puts it all back.
param([switch]$KeepWallpaper, [switch]$KeepSuggestions, [switch]$KeepDelay, [switch]$KeepLockScreen)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\tools\common.ps1"
$new = "$PSScriptRoot\target\release\mac-shell.exe"
if (-not (Test-Path $new)) { throw 'Build it first: cargo build --release' }
New-Item -ItemType Directory -Force $Home2 | Out-Null
if (-not (Test-Path $Before)) {
    [ordered]@{
        saved     = (Get-Date).ToString('s')
        wallpaper = Read-Value 'HKCU:\Control Panel\Desktop' 'WallPaper'
        values    = @()
    } | ConvertTo-Json -Depth 4 | Set-Content $Before
}
Stop-Shell
Copy-Item $new $Exe -Force
foreach ($f in 'dunes-dark.png', 'dunes-light.png', 'Inter.ttf', 'Inter-LICENSE.txt') { Copy-Item "$PSScriptRoot\assets\$f" $Home2 -Force }
Set-ItemProperty $RunKey 'mac-shell' "`"$Exe`""
[void](& "$PSScriptRoot\tools\start-menu.ps1")
if (-not $KeepSuggestions) { Set-Off $Quiet }
if (-not $KeepDelay) { Set-Off $Early }
if (-not $KeepLockScreen) { Set-Off $Lock }
if (-not $KeepWallpaper) {
    $light = (Read-Value 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' 'AppsUseLightTheme') -eq 1
    Set-Wallpaper (Join-Path $Home2 $(if ($light) { 'dunes-light.png' } else { 'dunes-dark.png' }))
}
explorer.exe $Exe   # started by Windows itself, so closing this window does not close the desktop
'Installed. Settings: ' + (Join-Path $Home2 'config.toml')
