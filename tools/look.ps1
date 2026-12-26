# Photographs the whole desktop over our own wallpaper, so no private window is ever in the picture.
param([Parameter(Mandatory)][string]$Out, [ValidateSet('dark', 'light')][string]$Mode = 'dark')
. "$PSScriptRoot\guard.ps1"
$root = Split-Path $PSScriptRoot; $exe = "$root\target\release\mac-shell.exe"
if (Get-Process mac-shell -ErrorAction SilentlyContinue) { 'mac-shell is already running, quit it first'; exit 2 }
$cfg = Join-Path ([IO.Path]::GetTempPath()) "mac-shell-look-$Mode-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $cfg, $Out -Force | Out-Null
(Get-Content "$root\config.default.toml" -Raw).Replace('theme = "auto"', "theme = `"$Mode`"").Replace('text = "auto" ', "text = `"$(if ($Mode -eq 'dark') { 'white' } else { 'black' })`" ") .Replace('player = ""', 'player = "powershell"') | Set-Content "$cfg\config.toml" # the song of our silent player, never the user's
$env:MAC_SHELL_CONFIG = $cfg
Copy-Item "$PSScriptRoot\sample-notes.txt" $cfg
function Shot($n, $x, $y, $w, $h) { Assert-Covered $x $y $w $h $back; & "$PSScriptRoot\shot.ps1" -X $x -Y $y -W $w -H $h -Out "$Out\$Mode-$n.png" }
Start-Process $exe; Start-Sleep 4
$player = Start-Process powershell.exe -ArgumentList "-NoProfile -File `"$PSScriptRoot\player.ps1`" -Dir `"$cfg`"" -WindowStyle Hidden -PassThru
$back = Start-Cover "$root\assets\folds-$Mode.png"
try {
    & $exe menu 0; Start-Sleep -Milliseconds 700; Shot 'menu' 0 0 1920 1200; & $exe close; Start-Sleep -Milliseconds 300
    & $exe dock-hover 4; Start-Sleep -Milliseconds 700; Shot 'dock' 440 1000 1040 200; & $exe dock-hover -1; Start-Sleep -Milliseconds 400
    & $exe dock-menu 0; Start-Sleep -Milliseconds 700; Shot 'dockmenu' 400 900 700 300; & $exe close; Start-Sleep -Milliseconds 300
    & $exe control; Start-Sleep -Milliseconds 900; Shot 'control' 1460 0 460 620; & $exe control; Start-Sleep -Milliseconds 300
    & $exe notifications; Start-Sleep -Milliseconds 1200; Shot 'center' 1440 0 480 1000; & $exe notifications; Start-Sleep -Milliseconds 500
    & $exe search; Start-Sleep -Milliseconds 900; Shot 'search' 440 120 1040 200; & $exe search; Start-Sleep -Milliseconds 300
    & $exe apps; Start-Sleep 2; Shot 'apps' 0 0 1920 1200; & $exe apps
} finally { 'stop' | Set-Content "$cfg\stop.txt"; & $exe quit; Start-Sleep 1; if (-not $back.HasExited) { Stop-Process $back -ErrorAction SilentlyContinue } }
