# Read only: how long after signing in Windows started its startup programs and mac-shell, from Windows' own log.
param([int]$Last = 4)
$from = (Get-Date).AddDays(-14)
$ons = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Winlogon'; Id = 7001; StartTime = $from } -MaxEvents $Last -ErrorAction SilentlyContinue | Sort-Object TimeCreated)
$log = @(Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Shell-Core/Operational'; Id = 9705, 9707; StartTime = $from } -ErrorAction SilentlyContinue | Sort-Object TimeCreated)
$ready = (Get-Item "$env:USERPROFILE\.config\mac-shell\started.txt" -ErrorAction SilentlyContinue).LastWriteTime
foreach ($o in $ons) {
    $t = $o.TimeCreated; $mine = @($log | Where-Object { $_.TimeCreated -ge $t -and $_.TimeCreated -lt $t.AddMinutes(3) })
    $sec = { param($e) if ($e) { '{0:n1} s' -f ($e.TimeCreated - $t).TotalSeconds } else { 'not at all' } }
    $first = $mine | Where-Object { $_.Id -eq 9705 -and $_.Message -match '\\Run\W' } | Select-Object -First 1
    $shell = $mine | Where-Object { $_.Id -eq 9707 -and $_.Message -match 'mac-shell' } | Select-Object -First 1
    $line = "signed in $($t.ToString('d MMM HH:mm:ss')): startup programs began after $(& $sec $first), mac-shell was started after $(& $sec $shell)"
    if ($shell -and $ready -ge $shell.TimeCreated -and $ready -lt $shell.TimeCreated.AddMinutes(1)) { $line += (', its menu bar was ready after {0:n1} s' -f ($ready - $t).TotalSeconds) }
    $line
}
"Windows waits before startup programs: $(if ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize' -ErrorAction SilentlyContinue).StartupDelayInMSec -eq 0) { 'no' } else { 'yes' })"
