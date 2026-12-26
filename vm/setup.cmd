@echo off
rem Runs once inside the test VM as administrator. The tests need administrator rights without a question each time, to
rem change files that are protected on purpose. Never do this on a real PC.
reg query "HKLM\SOFTWARE\Oracle\VirtualBox Guest Additions" >nul 2>nul || (echo This is only for the test VM. & exit /b 1)
schtasks /create /tn root /tr C:\t\do.cmd /sc once /st 00:00 /rl highest /ru tester /it /f >C:\t\setup.txt 2>&1
