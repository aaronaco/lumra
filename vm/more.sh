#!/bin/bash
# The slower tests: more.sh [names]
cd "$(dirname "$0")/.." && . vm/vm.sh
check() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1 (is $2, not $3)"; fi; }
is() { open && echo open || echo locked; }
has() { glog | grep -c "$1"; }
where() { shot where; python D:/codes/mac-signin/vm/where.py where | tr -d '\r'; }
ready() { unlock >/dev/null || exit 1; gcmd 'del C:\mac-signin\tries.txt C:\mac-signin\sends.txt 2>nul' >/dev/null; }
try() { ready; bash vm/try.sh "$1" "$2" "$3" >/dev/null; }
admin() { keys e0 5b 13 93 e0 db; sleep 2; typetext "$1"; sleep 1; keys 1d 2a 1c 9c aa 9d; sleep 5; keys 38 15 95 b8; sleep 4; }
t_idle() { try pin "" t-idle; typetext 12; sleep 50; shot t-idle-3-later; space; sleep 4; check 'left alone, the page goes away once' "$(( $(has 'page ended') > 0 ))" 1; keys 0e 8e; typefile pin.txt; sleep 1; shot t-idle-4-typed; enter; sleep 5; check 'and what was typed before is gone, the PIN unlocks' $(is) open; }
t_screen() { ready; "$V" controlvm $N setvideomodehint 1920 1200 32; sleep 5; bash vm/try.sh pin "" t-screen >/dev/null; typefile pin.txt; sleep 1; enter; sleep 5; check '1920 x 1200 works too (the VM cannot change its size while it is locked)' $(is) open; "$V" controlvm $N setvideomodehint 1024 768 32; sleep 3; glog | grep "page "; }
t_direct() { ready; admin 'reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\Personalization /v NoLockScreen /t REG_DWORD /d 1 /f'; keys 2a aa; winl; sleep 8; shot t-direct-1; typefile pin.txt; sleep 1; enter; sleep 5; check "Win+L goes straight to our page" $(is) open; }
t_signout() { ready; gcmd '(echo pin)>C:\mac-signin\mode.txt & del C:\mac-signin\log.txt' >/dev/null; keys e0 5b 13 93 e0 db; sleep 2; typetext 'shutdown /l'; enter; for i in 1 2 3 4 5 6 7 8 9; do sleep 8; w=$(where); [[ $w == p* ]] && break; space; done; shot t-signout-1; check "when nobody is signed in, Windows' own sign-in is there ($w)" "${w:0:1}" p; check 'our page did not come' $(has 'page ') 0; glog | grep 'asked for'; }
# After a restart the VM signs in by itself, so only the log tells. Takes over two minutes.
t_restart() { ready; gcmd '(echo pin)>C:\mac-signin\mode.txt & del C:\mac-signin\log.txt & shutdown /r /t 0' >/dev/null; sleep 90; check 'our page did not come' $(has 'page ') 0; check 'because nobody was signed in' "$(( $(has 'signed in: false') > 0 ))" 1; }
for t in ${@:-idle screen direct signout}; do s=$SECONDS; t_$t; echo "      $t: $((SECONDS-s)) s"; done
