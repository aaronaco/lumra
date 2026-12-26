#!/bin/bash
# The worst case inside the VM: the page is frozen, somebody uses the power button, signs in with Windows' own box and
# switches the page off in the Start menu. The VM normally signs in by itself after a start, so that is off for this.
cd "$(dirname "$0")/.." && . vm/vm.sh
check() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1 (is $2, not $3)"; fi; }
where() { shot where; python D:/codes/mac-signin/vm/where.py where | tr -d '\r'; }
own() { for i in $(seq ${1:-15}); do case $(where) in p*) echo yes; return;; esac; [ $((i % 4)) = 3 ] && space; sleep 1; done; echo no; }
WL='HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
step1() { unlock >/dev/null || exit 1; root "reg add \"$WL\" /v AutoAdminLogon /d 0 /f" >/dev/null; behave freeze; keys 2a aa; sleep 1; winl
  for i in $(seq 20); do glog | grep -q ' page [0-9]' && break; sleep 1; done; sleep 3; shot l-1-frozen; "$V" controlvm $N reset; echo "power button"; }
step2() { local w; for i in $(seq 30); do w=$(where); case $w in p*) break;; esac; [ $i -gt 6 ] && [ $((i % 4)) = 0 ] && space; sleep 2; done
  shot l-2-after-the-start; check "after the start Windows' own sign-in is there ($w)" "${w:0:1}" p; }
step3() { unlock; for i in $(seq 20); do open 2>/dev/null && break; sleep 3; done; check 'it lets us in' "$(open && echo open)" open; glog | tail -3; }
step4() { keys e0 5b e0 db; sleep 4; typetext 'Mac sign-in'; sleep 5; shot l-3-start-menu; enter; sleep 25; shot l-4-question; }
step5() { keys 38 15 95 b8; yes_box; for i in 1 2 3 4 5 6 7 8; do sleep 2; [ "$(gcmd "$O\\signin.exe status" | cut -d: -f1)" = off ] && break; done; sleep 2; shot l-5-done; enter; check 'it is off' "$(gcmd "$O\\signin.exe status" | cut -d: -f1)" off; }
step6() { behave pin; keys 2a aa; sleep 1; winl; check "and locking shows Windows' own" $(own) yes; shot l-6-locked; check 'without asking us' "$(glog 2>/dev/null | grep -c 'asked for')" 0; unlock
  root "reg add \"$WL\" /v AutoAdminLogon /d 1 /f" >/dev/null; }
for n in ${@:-1 2 3 4 5 6}; do step$n; done
