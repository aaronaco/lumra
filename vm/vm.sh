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
    --exe 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -- powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$1" | tr -d '\r'
}
put() { local u=tester; [ -n "$ADMIN" ] && u=Administrator; "$V" guestcontrol $N copyto --username $u --passwordfile "$W\\password.txt" --target-directory "$2" "$1"; }
glog() { guest 'Get-Content C:\mac-signin\log.txt'; }
state() { "$V" showvminfo $N --machinereadable | grep '^VMState=' | tr -d '\r'; }
snap() { "$V" snapshot $N take "$1" --live 2>&1 | tail -1; }
