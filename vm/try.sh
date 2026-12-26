#!/bin/bash
# One try inside the VM: lock it, look, type, look again. try.sh <mode> <files with what to type, a+b> <name>
# Pictures go to D:\VMs\mac-signin\shots, the steps are in C:\mac-signin\log.txt inside the VM.
. "$(dirname "$0")/vm.sh"
mode=$1 what=$2 name=$3
open || { echo 'the VM is locked, sign in first'; exit 1; }
rm -f $H/shots/$name-[0-9]*.png
gcmd "(echo $mode)>C:\\mac-signin\\mode.txt & del C:\\mac-signin\\log.txt 2>nul"
keys 2a aa; sleep 2; winl; sleep 6; shot "$name-1-locked"
# A key takes Windows' clock picture away. A slow VM may miss it, so again until our page is there, and then empty it.
if [[ $mode == crash* ]]; then space; sleep 6
else for i in 1 2 3 4; do
  space; for j in 1 2 3 4 5 6 7 8; do glog | grep -q ' page [0-9]' && break 2; sleep 1; done
done; sleep 1; keys 0e 8e 0e 8e 0e 8e 0e 8e; sleep 1; fi
shot "$name-2-after-a-key"
n=3
for f in ${what//+/ }; do
  typefile "$f"; sleep 1; shot "$name-$n-typed"; n=$((n+1))
  enter; sleep 5; shot "$name-$n-after-enter"; n=$((n+1))
done
glog
