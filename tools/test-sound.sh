#!/bin/bash
# Sound devices that go and come back while the desktop runs, inside the test VM of mac-signin (it needs a sound card there:
# VBoxManage modifyvm mac-signin --audio-driver null --audio-controller hda --audio-enabled on). Another program can be
# given to compare: tools/test-sound.sh 'D:\old\mac-shell.exe'.
cd "$(dirname "$0")/.." && . ../mac-signin/vm/vm.sh
D='C:\t\ms'; bad=0; exe=${1:-'D:\codes\mac-shell\target\release\mac-shell.exe'}
r() { gcmd "$1" 2>/dev/null; }
check() { if [ "$1" = 0 ]; then echo "PASS $2 ${3:-}"; else echo "FAIL $2 ${3:-}"; bad=$((bad + 1)); fi; }
ids() { r 'tasklist /fo csv /nh' | grep -i '^"mac-shell.exe"' | cut -d'"' -f4 | sort -n | tr '\n' ' '; }
crashes() { r 'wevtutil qe Application /c:200 /rd:true /f:text /q:*[System[(EventID=1000)]]' | grep -ci 'faulting application name: mac-shell'; }
unlock || exit 1
r "$D\\go.cmd quit & ping -n 3 127.0.0.1 >nul & taskkill /f /im mac-shell.exe & md $D\\cfg" >/dev/null
sed 's/\r$//' config.default.toml > $H/config.toml
printf '%s\r\n' '@set MAC_SHELL_CONFIG=C:\t\ms\cfg' '@C:\t\ms\mac-shell.exe %*' > $H/go.cmd
printf '%s\r\n' '@set MAC_SHELL_CONFIG=C:\t\ms\cfg' '@start "" C:\t\ms\mac-shell.exe' > $H/desk.cmd
for f in "$exe" 'D:\codes\mac-shell\assets\Inter.ttf' "$W\\go.cmd" "$W\\desk.cmd"; do put "$f" $D | grep -i error; done
put "$W\\config.toml" "$D\\cfg" | grep -i error
dev=$(root 'pnputil /enum-devices /class MEDIA /connected' | sed -n 's/^Instance ID: *//p' | head -1)
[ -n "$dev" ]; check $? 'the VM has a sound card'; [ -n "$dev" ] || exit 1
c0=$(crashes); r "explorer $D\\desk.cmd"; sleep 10; was=$(ids)
[ "$(wc -w <<<"$was")" = 2 ]; check $? 'it runs' "($was)"
n=0; for what in disable enable disable enable; do root "pnputil /$what-device \"$dev\"" | grep -qi 'successfully' && n=$((n + 1)); sleep 2; done
[ $n = 4 ]; check $? 'the sound card went and came back twice' "($n changes)"
sleep 3; now=$(ids); c1=$(crashes)
[ "$was" = "$now" ]; check $? 'the same program still runs' "($now)"
[ "$c0" = "$c1" ]; check $? 'and nothing has crashed' "($c0 before, $c1 now)"
r "$D\\go.cmd quit"; exit $bad
