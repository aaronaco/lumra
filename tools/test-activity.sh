#!/bin/bash
# Activity Monitor with a real mouse and real keys, inside the test VM of mac-signin. The PC itself is not touched.
# test-keys.sh new puts the program in there. It only stops programs that this test has started.
cd "$(dirname "$0")/.." && . ../mac-signin/vm/vm.sh
D='C:\t\ms'; bad=0
r() { gcmd "$1" 2>/dev/null; }
check() { if [ "$1" = 0 ]; then echo "PASS $2 ${3:-}"; else echo "FAIL $2 ${3:-}"; bad=$((bad + 1)); fi; }
told() { r "del $D\\cfg\\activity.txt 2>nul & $D\\go.cmd activity-list & ping -n 2 127.0.0.1 >nul & type $D\\cfg\\activity.txt"; }
is() { grep -o "$1=[^ ]*" <<<"$t" | head -1 | cut -d= -f2; }
click() { # the middle of a part of the window
  local at; at=$(awk -F' [|] ' -v z="$1" '$1 == z { split($2, p, " "); print int((p[1] + p[3]) / 2), int((p[2] + p[4]) / 2) }' <<<"$t")
  [ -n "$at" ] && powershell -NoProfile -File ../mac-signin/vm/mouse.ps1 $at; sleep 1; t=$(told)
}
unlock || exit 1
many() { r tasklist | grep -ci mac-shell; }
before=$(many) # the settings may be open, too
printf '%s\r\n' '@copy /y C:\Windows\System32\PING.EXE C:\t\dummy.exe >nul' '@start "" /b C:\t\dummy.exe -n 600 127.0.0.1' '@start "" /b C:\t\dummy.exe -n 600 127.0.0.1' '@start notepad' '@ping -n 8 127.0.0.1 >nul' '@start "" C:\t\ms\mac-shell.exe activity' > $H/act.cmd
printf '%s\r\n' '@set MAC_SHELL_CONFIG=C:\t\ms\cfg' '@call C:\t\ms\act.cmd' '@ping -n 600 127.0.0.1 >nul' > $H/actrun.cmd
for f in act.cmd actrun.cmd; do put "$W\\$f" $D | grep -i error; done
r "explorer $D\\actrun.cmd"; sleep 22; t=$(told); shot activity-1-cpu
[ "$(is active)" = true ] && [ "$(is all)" -gt 20 ]; check $? 'it opens in front with the programs' "($(is all) programs, $(is named) with a file, $(is cpu)% busy)"
[ "$(is by)" = Cpu ] && [ "$(is sorted)" = true ]; check $? 'the busiest one is on top'
click 'Page(1)'; shot activity-2-memory; [ "$(is page)" = Memory ] && [ "$(is by)" = Memory ] && [ "$(is sorted)" = true ]; check $? 'the other page sorts by memory'
click 'Head(Memory)'; [ "$(is down)" = false ] && [ "$(is sorted)" = true ]; check $? 'a click on the column turns the order round'
typetext dummy; sleep 1; t=$(told); [ "$(is find)" = dummy ] && [ "$(is shown)" = 1 ]; check $? 'typing finds one program' "($(is shown))"
click 'Line(0)'; [ "$(is picked)" = 'Some(0)' ]; check $? 'a click chooses it'
keys e0 53 e0 d3; sleep 1; t=$(told); shot activity-3-ask; [[ $(sed -n 's/.*ask=\(Some([^)]*)\{1,2\}\).*/\1/p' <<<"$t") == *'false, false, 2'* ]]; check $? 'Delete asks first, for both processes, with nothing to close' "($(grep -o 'ask=.*active' <<<"$t"))"
esc; sleep 1; t=$(told); [ "$(is ask)" = None ] && r tasklist | grep -qi dummy; check $? 'Escape leaves it running'
keys e0 53 e0 d3; sleep 1; t=$(told); click Force; sleep 2; t=$(told); ! r tasklist | grep -qi dummy; check $? 'Force Quit ends both'
esc; sleep 1; typetext notepad; sleep 1; t=$(told); click 'Line(0)'; click Stop; shot activity-4-quit; [[ $(grep -o 'ask=.*active' <<<"$t") == *'(true, false'* ]]; check $? 'the cross asks too, and this one can be closed'
enter; sleep 3; ! r tasklist | grep -qi notepad; check $? 'Enter closes it'
esc; sleep 1; typetext winlogon; sleep 1; t=$(told); click 'Line(0)'; click Stop; shot activity-5-needed; [[ $(grep -o 'ask=.*active' <<<"$t") == *', true,'* ]]; check $? 'a part of Windows cannot be stopped'
enter; esc; sleep 1; t=$(told); click Mini; sleep 1; a=$(is looks); sleep 5; t=$(told); shot activity-6-minimised; [ "$(is looks)" = "$a" ]; check $? 'minimised it does not look' "($a looks)"
r "$D\\go.cmd activity" >/dev/null; sleep 2; t=$(told); [ "$(is active)" = true ] && [ "$(is looks)" -ge "$a" ]; check $? 'and it comes back'
click Close; sleep 1; [ "$(many)" = "$before" ]; check $? 'closed it is gone'
exit $bad
