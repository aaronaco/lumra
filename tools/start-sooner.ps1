# Stops Windows from holding back the programs that start with it, for this user. -Undo puts that back. Works from the next sign-in.
param([switch]$Undo)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
if ($Undo) {
    foreach ($q in $Early) {
        $old = ((Get-Content $Before -Raw | ConvertFrom-Json).values | Where-Object { $_.key -eq $q[0] -and $_.name -eq $q[1] }).old
        if ($null -eq $old) { Remove-ItemProperty $q[0] $q[1] -ErrorAction SilentlyContinue } else { Set-ItemProperty $q[0] $q[1] $old -Type DWord }
    }
} else { Set-Off $Early }
foreach ($q in $Early) { $v = Read-Value $q[0] $q[1]; "$($q[1]): $(if ($null -eq $v) { 'not set, so Windows waits' } else { $v })" }
