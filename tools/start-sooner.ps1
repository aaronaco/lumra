# Stops Windows from holding back the programs that start with it, for this user. -Undo puts that back. Works from the next sign-in.
param([switch]$Undo)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
if ($Undo) { Set-Back $Early } else { Set-Off $Early }
foreach ($q in $Early) { $v = Read-Value $q[0] $q[1]; "$($q[1]): $(if ($null -eq $v) { 'not set, so Windows waits' } else { $v })" }
