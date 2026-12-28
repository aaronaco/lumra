#!/bin/bash
# Going from account to account on our page: others.sh [names], in this order. `setup` adds two to the VM: "second" with the
# VM's password, and "blank" without one. The first time that Windows signs somebody in takes it several minutes in there.
cd "$(dirname "$0")/.." && . vm/vm.sh
# After a failure the log and the screen are kept in the folder with the pictures.
check() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1 (is $2, not $3)"; shot fail-$t; glog >$H/shots/fail-$t.txt; fi; }
has() { glog 2>/dev/null | grep -ac "$1"; }
right() { keys e0 4d e0 cd; sleep 1; }
root() { ADMIN=1 gcmd "$1"; }   # setup.cmd's way needs the first account in front
left() { keys e0 4b e0 cb; sleep 1; }
# Whose desktop is on the screen, also while it is locked.
who() { guest '(Get-CimInstance Win32_ComputerSystem).UserName' 2>/dev/null | tr 'A-Z' 'a-z' | sed 's/.*\\//'; }
came() { local w; for i in $(seq ${2:-15}); do open && w=$(who) && [ "$w" = "$1" ] && break; sleep 4; done; echo ${w:-nobody}; }
lock() { behave "${1:-pin}"; keys 2a aa; sleep 1; winl; }
page() { for i in $(seq 25); do [ $(has ' page [0-9]') -gt 0 ] && { sleep 1; keys 0e 8e 0e 8e 0e 8e; sleep 1; echo yes; return; }; [ $((i % 5)) = 3 ] && space; sleep 1; done; echo no; }
sent() { sleep 1; enter; }
quiet() { check 'our page waited, and nothing stays counted' "$(has 'no answer')$(gcmd "dir /b $O" | grep -c sends)" 00; }
# With Windows' clock picture, half a minute without a key starts the screen again, and the first account is back in the
# middle. So the steps in between have to be quick. Without the picture (--straight) everything stays.
# In the row: Administrator, blank, second, tester.
t_setup() { unlock >/dev/null; root "net user second $(tr -d '\r\n' <$H/password.txt) /add /y & net user blank /add" >/dev/null; check 'both accounts are there' $(gcmd 'net user' | grep -aow 'second\|blank' | sort -u | wc -l) 2; }
t_second() { lock; check 'our page is there' $(page) yes; left; shot o-second; typefile password.txt; sent; check 'the password of another account opens its desktop' "$(came second)" second; quiet; }
t_back() { lock; check 'our page is there for the second one, who has no PIN' $(page) yes; shot o-back; right; typefile pin.txt; sent; check 'the PIN of the first one brings back that desktop' "$(came tester)" tester; quiet; }
t_wrong() { lock; page >/dev/null; left; typefile wrong.txt; sent; sleep 5; shot o-wrong; check 'a wrong password is refused, and the page stays' "$(has 'says c000006d')$(has 'page ended')" 10; typefile password.txt; sent; check 'then the right one works' "$(came second)" second; t_back; }
t_wiped() { lock; page >/dev/null; left; typefile wrong.txt; sleep 1; right; shot o-wiped; typefile pin.txt; sent; check 'what was typed for another account is gone' "$(came tester)" tester; }
t_alone() {
  local n=1; gcmd "if exist $O\\straight.txt echo straight" | grep -q straight && n=0
  lock; page >/dev/null; left; shot o-alone-1; sleep 65; shot o-alone-2
  check "left alone with another account in the middle, the page starts again: $n" "$(( $(has 'page ended') > 0 ))" $n
  space; sleep 4; for i in 1 2 3 4; do keys 0e 8e; done; [ $n = 0 ] && right; typefile pin.txt; sent
  check 'and the PIN of the first one unlocks' "$(came tester)" tester
}
# Our Enter for Windows' OK button may arrive at our own page. It must not send an empty password.
t_ownkey() { lock 'own key'; page >/dev/null; left; typefile wrong.txt; sent; sleep 6; check 'our own Enter sends nothing and is pressed again' "$(has 'came to us')$(has 'enter, asking')$(has 'says c000006d')" 111; typefile password.txt; sent; check 'then the right password works' "$(came second)" second; t_back; }
t_blank() { lock; page >/dev/null; left; left; shot o-blank; sent; check 'an account without a password only needs Enter' "$(came blank 45)" blank; quiet; }
t_blankback() { lock; check 'our page is there for that one too' $(page) yes; sent; check 'it unlocks with Enter as well' "$(came blank)" blank; lock; page >/dev/null; right; right; typefile pin.txt; sent; check 'and back again' "$(came tester)" tester; }
for t in ${@:-second back wrong ownkey wiped alone blank blankback}; do s=$SECONDS; t_$t; echo "      $t: $((SECONDS-s)) s"; done
