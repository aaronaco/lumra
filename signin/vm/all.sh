#!/bin/bash
# The tests of the page inside the VM, one after the other: all.sh [names]. Each says PASS or FAIL.
cd "$(dirname "$0")/.." && . vm/vm.sh
click() { pwsh -NoProfile -File vm/mouse.ps1 -X $1 -Y $2; }
check() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1 (is $2, not $3)"; fi; }
is() { open && echo open || echo locked; }
has() { glog | grep -c "$1"; }
where() { shot where; python D:/codes/mac-shell/signin/vm/where.py where | tr -d '\r'; }
# Windows' PIN box, with another key now and then: one that comes while Windows starts its sign-in again is lost.
own() { local w; for i in $(seq 20); do w=$(where); [ $w = pin ] && break; [ $((i % 4)) = 1 ] && space; sleep 1; done; echo $w; }
ready() { unlock >/dev/null || exit 1; }
try() { ready; bash vm/try.sh "$1" "$2" "$3" >/dev/null; }
t_pin() { try pin pin.txt t-pin; check 'the right PIN unlocks' $(is) open; }
t_wrong() { try pin wrong.txt+pin.txt t-wrong; check 'a wrong PIN, then the right one, unlocks' $(is) open; }
t_password() { try password password.txt t-password; check 'the password unlocks' $(is) open; }
t_wrongpw() { try password wrong.txt+password.txt t-wrongpw; check 'a wrong password, then the right one, unlocks' $(is) open; }
t_three() { try pin wrong.txt+wrong.txt+wrong.txt t-three; check 'after three wrong PINs' $(is) locked; check "Windows' own message is there" $(where) message; enter; sleep 2; check "and then its PIN box" $(where) pin; }
t_esc() { try pin "" t-esc; esc; sleep 2; check "Esc brings Windows' own PIN box" $(where) pin; ready; check 'which unlocks' $(is) open; }
t_click() { try pin "" t-click; typefile pin.txt; sleep 1; click 595 706; sleep 5; check 'a click on the arrow unlocks' $(is) open; try pin "" t-click2; click 512 750; sleep 2; check "a click on the line below brings Windows' own PIN box" $(where) pin; }
t_crash() { try crash "" t-crash; sleep 12; check 'after crashes at the start the PIN box of Windows is there' $(own) pin; typefile pin.txt; sleep 1; enter; sleep 5; check 'which unlocks' $(is) open; check 'after two tries' $(has 'crashing on purpose') 2; }
t_late() { try 'crash late' wrong.txt t-late; sleep 6; space; sleep 5; typefile wrong.txt; sleep 1; enter; sleep 10; check 'after two crashes while signing in it stays away' $(own) pin; typefile pin.txt; sleep 1; enter; sleep 5; check "and Windows' own box unlocks" $(is) open; check 'two of them' $(has 'crashing on purpose') 2; }
for t in ${@:-pin wrong password wrongpw three esc click crash late}; do s=$SECONDS; t_$t; echo "      $t: $((SECONDS-s)) s"; done
unlock >/dev/null; behave pin
