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
O='C:\Progra~1\mac-signin'   # our folder in there. The short name needs no quotes.
glog() { gcmd "type $O\\log.txt"; }
# A command in the Run box, as a user would do it. "ask" is the same and says yes to Windows' question.
runbox() { keys e0 5b 13 93 e0 db; sleep 2; typetext "$1"; sleep 1; enter; }
# How the page behaves from now on, with a new log and nothing counted: pin, password, crash, "crash late", freeze.
behave() { root "echo $1>$O\\mode.txt& del $O\\log.txt $O\\tries.txt $O\\sends.txt" >/dev/null; }
# Waits for Windows' question about administrator rights. Alt+Y is yes.
question() { for i in $(seq 20); do shot where; [ "$(python D:/codes/mac-shell/signin/vm/where.py where | tr -d '\r')" = question ] && return 0; sleep 1; done; return 1; }
yes_box() { question && sleep 1 && keys 38 15 95 b8; }
# One line with administrator rights and without a question. vm/setup.cmd made that possible, only in this VM.
root() {
  local i id=run$RANDOM$RANDOM
  printf '@echo off\r\n(%s) >C:\\t\\out.txt 2>&1\r\necho %s >C:\\t\\done.txt\r\n' "$1" $id >$H/do.cmd
  gcmd 'del C:\t\done.txt C:\t\out.txt 2>nul' >/dev/null
  # A busy VM can lose the copy, and then the command from before would run again.
  for i in 1 2 3 4 5; do put "$W\\do.cmd" 'C:\t' >/dev/null; gcmd "findstr $id C:\\t\\do.cmd" 2>/dev/null | grep -q $id && break; sleep 3; done
  gcmd "schtasks /run /tn root >nul & (for /l %i in (1,1,30) do @findstr $id C:\\t\\done.txt >nul 2>&1 || ping -n 2 127.0.0.1 >nul) & type C:\\t\\out.txt"
}
state() { "$V" showvminfo $N --machinereadable | grep '^VMState=' | tr -d '\r'; }
# Only while the VM is off: taking one of the running VM hung it.
snap() { state | grep -q poweroff || { echo "switch the VM off first"; return 1; }; "$V" snapshot $N take "$1" 2>&1 | tail -1; }
off() { "$V" guestcontrol $N run --username tester --passwordfile "$W\\password.txt" --timeout 30000 --exe 'C:\Windows\System32\shutdown.exe' -- /s /t 0; for i in $(seq 45); do state | grep -q poweroff && return 0; sleep 2; done; return 1; }
# The built package into the VM. Then `root 'C:\t\pack\signin.exe install pin'` puts it in, over an older one too.
pack() { gcmd 'md C:\t\pack 2>nul & del /q C:\t\pack\*' >/dev/null; for f in signin.exe mac_signin.dll Inter.ttf Inter-LICENSE.txt; do put "D:\\codes\\mac-shell\\signin\\target\\pack\\$f" 'C:\t\pack' | grep -i error; done; }
# Whether the VM is unlocked right now. No answer counts as locked. Another account may be signed in and locked behind it.
open() { local t; t=$(gcmd tasklist | grep -a ' Console '); [[ ${t,,} == *explorer.exe* && ${t,,} != *logonui.exe* ]]; }
# Signing in takes long after a start, and a key in that time takes it back. Ends when a box or a message is there again.
welcome() { local i; for i in $(seq 30); do open 2>/dev/null && return 0; shot where; case $(python D:/codes/mac-shell/signin/vm/where.py where | tr -d '\r') in p*|message) return 1;; esac; sleep 2; done; return 1; }
# Unlocks the VM with Windows' own box, wherever the sign-in screen is right now.
unlock() {
  local w i
  open && return 0
  for i in 1 2 3 4 5 6; do
    shot where; w=$(python D:/codes/mac-shell/signin/vm/where.py where | tr -d '\r')
    case $w in
      pin) typefile pin.txt; sleep 5; welcome && return 0;;
      password) keys 1d 0e 8e 9d; typefile password.txt; sleep 1; enter; sleep 5; welcome && return 0;;
      message) enter; sleep 2;;
      *) open && return 0; if [ $((i % 2)) = 1 ]; then esc; else space; fi; sleep 4;;
    esac
  done
  echo "could not unlock"; return 1
}
