#!/bin/bash
# Our page when nobody is signed in yet, and the ways out of it: first.sh [names]. `setup` comes first: from then on the VM
# does not sign in by itself, until `end`. `start` and `stuck` start the VM again, which takes it minutes each time.
cd "$(dirname "$0")/.." && . vm/vm.sh
check() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1 (is $2, not $3)"; shot fail-$t; glog >$H/shots/fail-$t.txt; fi; }
# What happens is read off the screen, from outside. Asking a busy VM again and again makes it take no more commands
# ("VERR_DUPLICATE") until it starts again, so the log is only read when it is idle.
see() { shot where; python vm/where.py where all | tr -d '\r'; }
until_() { local i w; for i in $(seq ${2:-60}); do w=$(see); [[ $w == $1 ]] && break; [ "$1" = 'p*' ] && [ $((i % 4)) = 3 ] && space; sleep 2; done; echo $w; } # what comes, how long
idle() { local i n=0 l; for i in $(seq 60); do l=$("$V" metrics query $N Guest/CPU/Load/Idle 2>/dev/null | grep -aoE '[0-9]+\.[0-9]+%' | tail -1 | cut -d. -f1); [ ${l:-0} -ge 70 ] && n=$((n+1)) || n=0; [ $n -ge 3 ] && return 0; sleep 2; done; }
has() { glog 2>/dev/null | grep -ac "$1"; }
WL='HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
alone() { [ "$(gcmd "if exist $O\\alone.txt echo yes")" = yes ] && echo there || echo gone; }
# From Windows' own box to the desktop, or from ours.
in_() { local w=$(see); case $w in ours) clean; typefile pin.txt; enter;; password) keys 1d 0e 8e 9d; typefile password.txt; sleep 1; enter;; pin) typefile pin.txt;; esac; until_ desktop 60; }
# The log is new before each start, so one line in it means that this start has asked us.
fresh() { [ "$(see)" = desktop ] || in_ >/dev/null; [ "$(see)" = desktop ] || { echo "FAIL  not signed in before $t"; exit 1; }; idle; behave "${1:-pin}"; [ "$(gcmd "type $O\\mode.txt" | tr -d ' ')" = "${1:-pin}" ] || { echo "FAIL  the VM did not take the setting for $t"; exit 1; }; }
restart() { gcmd 'shutdown /r /t 0' >/dev/null; until_ other 30 >/dev/null; sleep 10; }
clean() { sleep 1; keys 0e 8e 0e 8e 0e 8e; sleep 1; }
t_setup() { [ "$(see)" = desktop ] || in_ >/dev/null; idle; root "reg add \"$WL\" /v AutoAdminLogon /d 0 /f" >/dev/null; pack; root 'C:\t\pack\signin.exe install pin --straight' | tail -1; root "del $O\\alone.txt" >/dev/null
  check 'the new page is in the VM' "$(root "certutil -hashfile $O\\lumra_signin.dll SHA256" | grep -aoE '^[0-9a-f]{64}')" "$(sha256sum target/pack/lumra_signin.dll | cut -c1-64)"; }
t_start() { fresh; restart; check 'after a start our page is there' $(until_ ours) ours; clean; shot n-start; typefile wrong.txt; enter; sleep 4; idle; check 'a wrong PIN is refused, and the page stays' $(see) ours; check 'the right one signs in' $(in_) desktop; idle
  check 'with the wallpaper' $(has 'wallpaper true') 1; check 'and Windows said no once' $(has 'says c000006d') 1; check 'and no note stays' $(alone) gone; }
t_signout() { fresh; keys e0 5b 13 93 e0 db; sleep 4; typetext 'shutdown /l'; sleep 1; enter; sleep 8; check 'after signing out our page is there' $(until_ ours) ours; check 'and the PIN signs in' $(in_) desktop; idle; check 'with nobody signed in before' $(has 'may come: true') 1; check 'and no note stays' $(alone) gone; }
# Nobody gets in, and somebody uses the power button.
t_stuck() { fresh; restart; check 'our page is there' $(until_ ours) ours; sleep 4; "$V" controlvm $N reset; sleep 10
  local w=$(until_ 'p*' 90); check "after the power button Windows' own box is there" ${w:0:1} p; shot n-stuck; check 'which signs in' $(in_) desktop; idle; check 'because we stayed away' $(has 'may come: false') 1
  fresh; restart; check 'and the next start has our page again' $(until_ ours) ours; check 'which signs in' $(in_) desktop; }
# Right after a start the PIN part takes long in there. The page keeps Enter for it, and takes nothing new until Windows has
# answered, so t_start waits for that.
# These sign out instead of starting the VM again: nobody is signed in then either, and it takes seconds.
out() { keys e0 5b 13 93 e0 db; sleep 4; typetext 'shutdown /l'; sleep 1; enter; until_ other 10 >/dev/null; }
t_esc() { fresh; out; check 'our page is there' $(until_ ours) ours; clean; esc; sleep 3; local w=$(until_ 'p*' 20); check "Esc brings Windows' own box" ${w:0:1} p; check 'which signs in' $(in_) desktop; check 'and no note stays' $(alone) gone; }
t_crash() { fresh crash; out; local w=$(until_ 'p*' 60); check "a page that crashes at the start: Windows' own box is there" ${w:0:1} p; check 'which signs in' $(in_) desktop; check 'after two crashes' $(has 'crashing on purpose') 2; }
t_freeze() { fresh freeze; out; check 'our page is there' $(until_ ours) ours; local w=$(until_ 'p*' 40); check "and frozen: Windows' own box is there" ${w:0:1} p; check 'which signs in' $(in_) desktop; check 'because it was closed' $(has 'our page is frozen') 1; }
t_end() { fresh; root "reg add \"$WL\" /v AutoAdminLogon /d 1 /f" >/dev/null; }
for t in ${@:-setup start signout stuck esc crash freeze end}; do s=$SECONDS; t_$t; echo "      $t: $((SECONDS-s)) s"; done
