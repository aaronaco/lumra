# Makes the lock screen quieter, as on a Mac: no widgets, no tips, no changing pictures. The picture itself comes from mac-shell.
# -ClearSignIn also takes away the blur behind the password box. That one holds for all users and needs an administrator.
# -Undo puts everything back, with -ClearSignIn only the blur. To keep your own picture after that, set wallpaper = false
# under [lock] in config.toml, or mac-shell shows the wallpaper again when it starts.
param([switch]$ClearSignIn, [switch]$Undo)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
$key = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System'; $name = 'DisableAcrylicBackgroundOnLogon'
if ($ClearSignIn) {
    if (-not (Test-Path $key)) { New-Item $key -Force | Out-Null }
    if ($Undo) { Remove-ItemProperty $key $name -ErrorAction SilentlyContinue } else { Set-ItemProperty $key $name 1 -Type DWord }
} elseif ($Undo) {
    # In this order: setting a picture switches the changing ones off.
    if (Test-Path $Exe) { Start-Process $Exe lock-restore -Wait }
    Set-Back $Lock
} else { Set-Off $Lock }
foreach ($q in $Lock) { $v = Read-Value $q[0] $q[1]; "$($q[1]): $(if ($null -eq $v) { 'not set' } else { $v })" }
"Blur behind the password box: $(if ((Read-Value $key $name) -eq 1) { 'off' } else { 'on' })"
