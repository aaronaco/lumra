@echo off
rem Puts Lumra on this PC for this user. No administrator rights are needed.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
pause
