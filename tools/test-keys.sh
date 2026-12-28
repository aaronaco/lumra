#!/bin/bash
# The Windows key, Windows+Tab and Mission Control with real keys and a real mouse, inside the test VM of mac-signin. The
# keys never reach the PC itself. "new" puts the program in there first. Pictures go to the shots folder of the VM.
cd "$(dirname "$0")/.." && . ../mac-signin/vm/vm.sh
D='C:\t\ms'; bad=0
r() { gcmd "$1" 2>/dev/null; }
check() { if [ "$1" = 0 ]; then echo "PASS $2 ${3:-}"; else echo "FAIL $2 ${3:-}"; bad=$((bad + 1)); fi; }
told() { r "del $D\\cfg\\overview.txt 2>nul & $D\\go.cmd overview-list & ping -n 2 127.0.0.1 >nul & type $D\\cfg\\overview.txt"; }
tab() { keys e0 5b 0f 8f e0 db; }          # Windows+Tab
win() { keys e0 5b e0 db; }                # the Windows key on its own
unlock || exit 1
if [ "$1" = new ]; then
  r "$D\\go.cmd quit & ping -n 3 127.0.0.1 >nul & md $D\\cfg 2>nul" >/dev/null
  sed 's/\r$//' config.default.toml > $H/config.toml
  printf '%s\r\n' '@set MAC_SHELL_CONFIG=C:\t\ms\cfg' '@C:\t\ms\mac-shell.exe %*' > $H/go.cmd
  printf '%s\r\n' '@set MAC_SHELL_CONFIG=C:\t\ms\cfg' '@start "" C:\t\ms\mac-shell.exe' > $H/desk.cmd
  printf '%s\r\n' '@start notepad' '@start mspaint' '@start "" explorer C:\t' > $H/apps.cmd
  for f in 'D:\codes\mac-shell\target\release\mac-shell.exe' 'D:\codes\mac-shell\assets\Inter.ttf' "$W\\go.cmd" "$W\\desk.cmd" "$W\\apps.cmd"; do put "$f" $D | grep -i error; done
  put "$W\\config.toml" "$D\\cfg" | grep -i error
fi
# The desktop of the VM starts them, because what this connection starts ends with it.
r tasklist | grep -qi mac-shell || { r "explorer $D\\desk.cmd"; sleep 8; }
[ "$1" = new ] && { r "explorer $D\\apps.cmd"; sleep 14; for i in $(seq 10); do [ "$(r tasklist | grep -ciE 'notepad|mspaint')" -ge 2 ] && break; sleep 3; done; sleep 4; }
shot keys-1-windows
tab; sleep 2; shot keys-2-overview; t=$(told); echo "$t"
[[ $t == now=Open* ]]; check $? 'Windows+Tab opens it'
n=$(grep -c '^Window(' <<<"$t"); [ "$n" -ge 2 ]; check $? 'with every window' "($n)"
keys e0 4b e0 cb; sleep 1; shot keys-3-chosen; told | grep -q 'selected=Some(Window'; check $? 'the arrows choose one'
esc; sleep 1; told | grep -q '^now=Closed'; check $? 'Escape closes it'
tab; sleep 1; tab; sleep 1; told | grep -q '^now=Closed'; check $? 'and so does Windows+Tab again'
# Enter goes to the chosen window, and a click of the VM's mouse to the one under it. The last line of the list is the
# window in front.
name() { grep '^Window(' <<<"$1" | cut -d'|' -f3 | sed -n "$2p"; }
tab; sleep 1; keys 0f 8f 0f 8f; sleep 1; t=$(told); i=$(grep -o 'selected=Some(Window([0-9]*' <<<"$t" | grep -o '[0-9]*$'); want=$(name "$t" $((i + 1))); enter; sleep 1
tab; sleep 1; t=$(told); [ -n "$want" ] && [ "$(name "$t" '$')" = "$want" ]; check $? 'Enter brings the chosen window to the front' "($want)"
want=$(name "$t" 1); at=$(sed -n 's/^Window(0) | \(.*\) | [0-9]* |.*$/\1/p' <<<"$t" | cut -d'|' -f1 | awk '{print int(($1+$3)/2), int(($2+$4)/2)}')
powershell -NoProfile -File ../mac-signin/vm/mouse.ps1 $at; sleep 1; shot keys-6-clicked
tab; sleep 1; t=$(told); [ -n "$want" ] && [ "$(name "$t" '$')" = "$want" ]; check $? 'and so does a click' "($want at $at)"; esc; sleep 1
win; sleep 2; shot keys-4-apps; win; sleep 1; shot keys-5-closed
keys e0 5b 13 93 e0 db; sleep 2; shot keys-7-run; esc   # Windows+R is still the Run box, and no app grid after it
for i in 1 6; do r "$D\\go.cmd settings $i"; sleep 5; shot keys-8-settings-$i; done
exit $bad
