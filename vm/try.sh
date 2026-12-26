#!/bin/bash
# One try inside the VM: lock it, look, type, look again. try.sh <mode> <how> <file with what to type> <name>
# Pictures go to D:\VMs\mac-signin\shots, the steps are in C:\mac-signin\log.txt inside the VM.
. "$(dirname "$0")/vm.sh"
mode=$1 how=$2 what=$3 name=$4
guest "Set-Content C:\\mac-signin\\mode.txt '$mode'; Set-Content C:\\mac-signin\\how.txt '$how'; Remove-Item C:\\mac-signin\\log.txt -ErrorAction SilentlyContinue"
locked() { guest "[bool](Get-Process LogonUI -ErrorAction SilentlyContinue)" | tail -1; }
echo "sign-in screen there before: $(locked)"
winl; sleep 5; shot "$name-1-locked"
space; sleep 5; shot "$name-2-after-a-key"
if [ -n "$what" ]; then
  typefile "$what"; sleep 1; shot "$name-3-typed"
  enter; sleep 6; shot "$name-4-after-enter"
fi
echo "sign-in screen there after: $(locked)"
glog
