#!/bin/bash
# Two accounts on one PC: the page has to show the one that is signed in, and its PIN has to unlock.
cd "$(dirname "$0")" && . ./vm.sh
unlock || exit 1
root 'net user Administrator /active:yes' | tail -1
[ "$1" = new ] && { pack; root 'C:\t\pack\signin.exe install pin' | tail -1; }
ADMIN= behave pin
winl; sleep 6; space   # a key takes Windows' clock picture away, if there is one
for i in $(seq 25); do glog 2>/dev/null | grep -qa ' page [0-9]' && break; sleep 2; done
space; sleep 3; keys 0e 8e 0e 8e 0e 8e 0e 8e; sleep 1; shot accounts; glog | grep -a 'accounts:\|the one of this\|users:\| page '
typefile pin.txt; sleep 1; enter; sleep 6
for i in 1 2 3 4 5; do open && { echo "PASS unlocked with the PIN of who is signed in"; exit 0; }; sleep 2; done
shot accounts-after; echo "FAIL still locked"; exit 1
