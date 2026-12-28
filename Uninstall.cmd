@echo off
rem Takes mac-shell away again and puts the settings of Windows back.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0uninstall.ps1" %*
pause
