#!/bin/bash
# The lists under the menu bar with a real mouse, inside the test VM of mac-signin. The mouse of the PC itself is not used.
# test-keys.sh new puts the program in there.
cd "$(dirname "$0")/.." && . ../mac-signin/vm/vm.sh
D='C:\t\ms'; bad=0
r() { gcmd "$1" 2>/dev/null; }
check() { if [ "$1" = 0 ]; then echo "PASS $2 ${3:-}"; else echo "FAIL $2 ${3:-}"; bad=$((bad + 1)); fi; }
told() { r "del $D\\cfg\\bar.txt 2>nul & $D\\go.cmd bar-list & ping -n 2 127.0.0.1 >nul & type $D\\cfg\\bar.txt"; }
slide() { powershell -NoProfile -File tools/slide.ps1 "$@"; sleep 1; }
place() { awk -v z="$1" '$1 == z { print $2, $3, $4, $5 }' <<<"$t"; }
shut() { r "$D\\go.cmd close" >/dev/null; sleep 1; }
unlock || exit 1
shut; t=$(told); read -r gl gt gr gb <<<"$(place Go)"; read -r wl _ wr _ <<<"$(place Window)"
[ -n "$gl" ] && [ -n "$wl" ]; check $? 'the bar is there' "(Go from $gl to $gr, Window to $wr)"
x=$((gl + 8)); y=$((gt + 8)); mid=$(((gt + gb) / 2))
slide $x $y $((wr - 6)) $((gb + 60)) 12 12; shot lists-1-slanted; t=$(told)
grep -q '^open=Some(Go)' <<<"$t" && grep -q '^hover=Some' <<<"$t"; check $? 'a slanted way into the list crosses the next title and the list stays' "($(grep -E '^(open|hover)' <<<"$t" | tr '\n' ' '))"
shut; slide $x $mid $((wl + 14)) $mid 8 12; t=$(told); shot lists-2-along
grep -q '^open=Some(Window)' <<<"$t"; check $? 'along the bar the next list opens' "($(grep '^open' <<<"$t"))"
# Towards the list, but then the mouse stays on the next title.
shut; slide $gr 2 $((wl + 6)) $((gb - 6)) 6 12; t=$(told)
grep -q '^open=Some(Window)' <<<"$t"; check $? 'and also when the mouse stops there' "($(grep '^open' <<<"$t"))"
shut; told | grep -q '^open=None'; check $? 'closed again'
exit $bad
