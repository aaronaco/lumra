@echo off
rem Runs inside the test VM as administrator. Puts the add-on in and tells Windows about it. "undo" takes it out.
rem Only a VM has the guest additions, so nothing happens on a real PC.
rem PowerShell needs over a minute to start in there, this does not.
reg query "HKLM\SOFTWARE\Oracle\VirtualBox Guest Additions" >nul 2>nul || (echo This is only for the test VM. & exit /b 1)
set ID={5B0E6C52-7C1D-4F0A-9A53-1F6F0F6F7A11}
set OURS="HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\%ID%"
set CLASS="HKLM\SOFTWARE\Classes\CLSID\%ID%"
if "%1"=="undo" (reg delete %OURS% /f & reg delete %CLASS% /f & echo taken out & exit /b 0)
reg add %CLASS% /ve /d "Mac sign-in" /f
reg add "HKLM\SOFTWARE\Classes\CLSID\%ID%\InprocServer32" /ve /d C:\mac-signin\mac_signin.dll /f
reg add "HKLM\SOFTWARE\Classes\CLSID\%ID%\InprocServer32" /v ThreadingModel /d Apartment /f
reg add %OURS% /ve /d "Mac sign-in" /f
echo put in
