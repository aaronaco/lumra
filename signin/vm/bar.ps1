# Like the PC: two English keyboards and the old language bar, for the user and for the sign-in screen.
$l = New-WinUserLanguageList en-PH; $l.Add('en-US'); Set-WinUserLanguageList $l -Force
Set-WinLanguageBarOption -UseLegacyLanguageBar
Copy-UserInternationalSettingsToSystem -WelcomeScreen $true -NewUser $false
foreach ($r in 'Registry::HKEY_USERS\.DEFAULT','HKCU:') { "== $r"; foreach ($k in 'Software\Microsoft\CTF\LangBar','Keyboard Layout\Preload','Keyboard Layout\Substitutes','Control Panel\International\User Profile') { $p = Get-ItemProperty "$r\$k" -ErrorAction SilentlyContinue; if ($p) { "$k : " + (($p.PSObject.Properties | Where-Object Name -notlike 'PS*' | ForEach-Object { "$($_.Name)=$($_.Value -join ',')" }) -join '; ') } else { "$k : -" } }; $m = (Get-ItemProperty "$r\Control Panel\Desktop" -ErrorAction SilentlyContinue).UserPreferencesMask; "mask: " + (($m | ForEach-Object { '{0:X2}' -f $_ }) -join ' ') }
