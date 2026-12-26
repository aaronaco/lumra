#!/bin/bash
# One try inside the VM: lock it, look, type, look again. try.sh <mode> <how> <files with what to type, a+b> <name>
# Pictures go to D:\VMs\mac-signin\shots, the steps are in C:\mac-signin\log.txt inside the VM.
. "$(dirname "$0")/vm.sh"
mode=$1 how=$2 what=$3 name=$4
open || { echo 'the VM is locked, sign in first'; exit 1; }
rm -f $H/shots/$name-[0-9]*.png
gcmd "(echo $mode)>C:\\mac-signin\\mode.txt & (echo $how)>C:\\mac-signin\\how.txt & del C:\\mac-signin\\log.txt 2>nul"
keys 2a aa; sleep 2; winl; sleep 6; shot "$name-1-locked"
space; sleep 6; shot "$name-2-after-a-key"
n=3
for f in ${what//+/ }; do
  typefile "$f"; sleep 1; shot "$name-$n-typed"; n=$((n+1))
  enter; sleep 5; shot "$name-$n-after-enter"; n=$((n+1))
done
glog
