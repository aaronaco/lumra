#!/bin/bash
# Two keyboard layouts and the old language bar, as on many PCs: the bar must not lie over the page, and "off" and
# "remove" give the setting back. bar.ps1 makes the VM so.
cd "$(dirname "$0")" && . ./vm.sh
unlock || exit 1
bad=0; is() { local s; s=$(root 'reg query HKU\.DEFAULT\Software\Microsoft\CTF\LangBar /v ShowStatus' | grep -o '0x[0-9]*'); [ "${s:-none}" = "$1" ] && echo "PASS $2" || { echo "FAIL $2: ${s:-none}"; bad=1; }; }
pack; root 'C:\t\pack\signin.exe remove & reg delete HKU\.DEFAULT\Software\Microsoft\CTF\LangBar /f' >/dev/null   # nothing noted from before
root 'C:\t\pack\signin.exe install pin' | tail -1; is 0x3 "installing hides the bar on the sign-in screen"
root 'C:\t\pack\signin.exe off' | tail -1; is none "off gives it back"
root 'C:\t\pack\signin.exe on' | tail -1; is 0x3 "on hides it again"
root 'C:\t\pack\signin.exe remove' | tail -1; is none "remove gives it back"
root 'reg add HKU\.DEFAULT\Software\Microsoft\CTF\LangBar /v ShowStatus /t REG_DWORD /d 4 /f' >/dev/null
root 'C:\t\pack\signin.exe install pin' | tail -1; root 'C:\t\pack\signin.exe install pin' >/dev/null; root 'C:\t\pack\signin.exe off' >/dev/null; is 0x4 "a value that was there before comes back, also after installing twice"
root 'C:\t\pack\signin.exe remove & reg delete HKU\.DEFAULT\Software\Microsoft\CTF\LangBar /f & C:\t\pack\signin.exe install pin' | tail -1; is 0x3 "and it is hidden at the end"
exit $bad
