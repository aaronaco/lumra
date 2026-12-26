# Runs inside the test VM as administrator. Puts the add-on in and tells Windows about it. -Undo takes it out.
param([switch]$Undo)
$id = '{5B0E6C52-7C1D-4F0A-9A53-1F6F0F6F7A11}'
$ours = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\$id"
$class = "HKLM:\SOFTWARE\Classes\CLSID\$id"
if ((Get-CimInstance Win32_ComputerSystem).Model -ne 'VirtualBox') { throw 'This is only for the test VM.' }
if ($Undo) { Remove-Item $ours, $class -Recurse -Force -ErrorAction SilentlyContinue; 'taken out'; return }
New-Item "$class\InprocServer32" -Force | Out-Null
Set-ItemProperty "$class" '(default)' 'Mac sign-in'
Set-ItemProperty "$class\InprocServer32" '(default)' 'C:\mac-signin\mac_signin.dll'
Set-ItemProperty "$class\InprocServer32" 'ThreadingModel' 'Apartment'
New-Item $ours -Force | Out-Null
Set-ItemProperty $ours '(default)' 'Mac sign-in'
'put in'
