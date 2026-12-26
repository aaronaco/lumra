#!/bin/bash
# One try inside the VM: lock it, look, type, look again. try.sh <mode> <how> <file with what to type> <name>
# Pictures go to D:\VMs\mac-signin\shots, the steps are in C:\mac-signin\log.txt inside the VM.
. "$(dirname "$0")/vm.sh"
mode=$1 how=$2 what=$3 name=$4
gcmd "(echo $mode)>C:\\mac-signin\\mode.txt & (echo $how)>C:\\mac-signin\\how.txt & del C:\\mac-signin\\log.txt 2>nul"
keys 2a aa; sleep 2; winl; sleep 7; shot "$name-1-locked"
space; sleep 8; shot "$name-2-after-a-key"
if [ -n "$what" ]; then
  typefile "$what"; sleep 2; shot "$name-3-typed"
  enter; sleep 6; shot "$name-4-after-enter"
fi
glog
