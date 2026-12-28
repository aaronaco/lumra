@echo off
rem Puts mac-shell on this PC for this user. No administrator rights are needed.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
pause
