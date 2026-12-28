#!/bin/bash
# The slower tests: more.sh [names]
cd "$(dirname "$0")/.." && . vm/vm.sh
check() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1 (is $2, not $3)"; fi; }
is() { open && echo open || echo locked; }
has() { glog | grep -c "$1"; }
where() { shot where; python D:/codes/mac-shell/signin/vm/where.py where | tr -d '\r'; }
ready() { unlock >/dev/null || exit 1; }
try() { ready; bash vm/try.sh "$1" "$2" "$3" >/dev/null; }
t_idle() { try pin "" t-idle; typetext 12; sleep 50; shot t-idle-3-later; space; sleep 4; check 'left alone, the page goes away once' "$(( $(has 'page ended') > 0 ))" 1; keys 0e 8e; typefile pin.txt; sleep 1; shot t-idle-4-typed; enter; sleep 5; check 'and what was typed before is gone, the PIN unlocks' $(is) open; }
t_screen() { ready; "$V" controlvm $N setvideomodehint 1920 1200 32; sleep 5; bash vm/try.sh pin "" t-screen >/dev/null; typefile pin.txt; sleep 1; enter; sleep 5; check '1920 x 1200 works too (the VM cannot change its size while it is locked)' $(is) open; "$V" controlvm $N setvideomodehint 1024 768 32; sleep 3; glog | grep "page "; }
for t in ${@:-idle screen}; do s=$SECONDS; t_$t; echo "      $t: $((SECONDS-s)) s"; done
