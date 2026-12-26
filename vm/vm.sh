#!/bin/bash
# Controls for the test VM. Keys and pictures only go to and come from the VM, never the real screen.
V="/c/Program Files/Oracle/VirtualBox/VBoxManage.exe"; N=mac-signin; W='D:\VMs\mac-signin'; H=/d/VMs/mac-signin
export MSYS_NO_PATHCONV=1
shot() { mkdir -p $H/shots; "$V" controlvm $N screenshotpng "$W\\shots\\$1.png"; }
keys() { "$V" controlvm $N keyboardputscancode "$@"; }
enter() { keys 1c 9c; }
esc() { keys 01 81; }
space() { keys 39 b9; }
winl() { keys e0 5b 26 a6 e0 db; }
typefile() { "$V" controlvm $N keyboardputfile "$W\\$1"; }   # what is typed is never shown
typetext() { "$V" controlvm $N keyboardputstring "$1"; }
# A PowerShell line inside the VM. ADMIN=1 uses the VM's administrator account.
guest() {
  local u=tester; [ -n "$ADMIN" ] && u=Administrator
  "$V" guestcontrol $N run --username $u --passwordfile "$W\\password.txt" --timeout ${T:-60000} --wait-stdout --wait-stderr \
    --exe 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -- -NoProfile -ExecutionPolicy Bypass -Command "$1" | tr -d '\r'
}
# The same with cmd, which starts much faster in there.
gcmd() {
  local u=tester; [ -n "$ADMIN" ] && u=Administrator
  "$V" guestcontrol $N run --username $u --passwordfile "$W\\password.txt" --timeout ${T:-60000} --wait-stdout --wait-stderr \
    --exe 'C:\Windows\System32\cmd.exe' -- /c "$1" | tr -d '\r'
}
put() { local u=tester; [ -n "$ADMIN" ] && u=Administrator; "$V" guestcontrol $N copyto --username $u --passwordfile "$W\\password.txt" "$1" "$2\\${1##*\\}"; }
glog() { gcmd 'type C:\mac-signin\log.txt'; }
state() { "$V" showvminfo $N --machinereadable | grep '^VMState=' | tr -d '\r'; }
# Only while the VM is off: taking one of the running VM hung it.
snap() { state | grep -q poweroff || { echo "switch the VM off first"; return 1; }; "$V" snapshot $N take "$1" 2>&1 | tail -1; }
off() { "$V" guestcontrol $N run --username tester --passwordfile "$W\\password.txt" --timeout 30000 --exe 'C:\Windows\System32\shutdown.exe' -- /s /t 0; for i in $(seq 45); do state | grep -q poweroff && return 0; sleep 2; done; return 1; }
# Puts a new add-on in, also while the sign-in screen still has the old one open.
newdll() { gcmd 'del C:\mac-signin\old-*.dll 2>nul & move C:\mac-signin\mac_signin.dll C:\mac-signin\old-%random%.dll & del C:\mac-signin\tries.txt 2>nul' >/dev/null; put 'D:\codes\mac-signin\target\release\mac_signin.dll' 'C:\mac-signin' 2>&1 | grep -i error; }
# Whether the VM is unlocked right now. No answer counts as locked.
open() { local t; t=$(gcmd tasklist); [[ ${t,,} == *explorer.exe* && ${t,,} != *logonui.exe* ]]; }
# Unlocks the VM with Windows' own box, wherever the sign-in screen is right now.
unlock() {
  local w
  open && return 0
  for i in 1 2 3 4 5 6; do
    shot where; w=$(python D:/codes/mac-signin/vm/where.py where | tr -d '\r')
    case $w in
      pin) typefile pin.txt; sleep 5; open && return 0;;
      password) keys 1d 0e 8e 9d; typefile password.txt; sleep 1; enter; sleep 5; open && return 0;;
      message) enter; sleep 2;;
      *) open && return 0; if [ $((i % 2)) = 1 ]; then esc; else space; fi; sleep 4;;
    esac
  done
  echo "could not unlock"; return 1
}
