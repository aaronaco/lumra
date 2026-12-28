#!/bin/bash
# Waits until Windows in the VM is signed in. Switches the VM off when it hangs: nothing written to its disk for 12 minutes
# while its processors run flat out. A hung VM only makes heat.
cd "$(dirname "$0")/.." && . vm/vm.sh
io() { powershell.exe -NoProfile -Command "\$p = Get-CimInstance Win32_Process -Filter \"Name='VBoxHeadless.exe'\" | Where-Object CommandLine -match '$N' | Sort-Object WriteTransferCount | Select-Object -Last 1; [long](\$p.WriteTransferCount / 1MB)" | tr -d '\r'; }
last=$(io); quiet=0
for i in $(seq 1 ${1:-200}); do
  sleep 30
  u=$("$V" guestproperty get $N /VirtualBox/GuestInfo/OS/LoggedInUsersList 2>/dev/null | tr -d '\r')
  case "$u" in *tester*) echo "ready at $(date +%T): $u"; exit 0;; esac
  case "$(state)" in *running*) ;; *) echo "stopped at $(date +%T): $(state)"; exit 2;; esac
  now=$(io); [ "$((now - last))" -gt 1 ] && quiet=0 || quiet=$((quiet + 1)); last=$now
  if [ $quiet -ge 24 ]; then shot hung; "$V" controlvm $N poweroff >/dev/null 2>&1; echo "hung, switched off at $(date +%T) after $now MB written"; exit 3; fi
done
echo "not ready at $(date +%T)"; exit 1
