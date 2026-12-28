#!/bin/bash
# Runs one of the scripts for the screen (test-dock-side, test-banners and so on) inside the test VM of mac-signin, on the
# desktop there, with the release build of now: tools/test-vm.sh test-dock-side. The PC itself is not touched.
cd "$(dirname "$0")/.." && . ../mac-signin/vm/vm.sh
R='C:\t\repo'; n=${1%.ps1}; shift
r() { gcmd "$1" 2>/dev/null; }
unlock || exit 1
r "C:\\t\\ms\\go.cmd quit & ping -n 4 127.0.0.1 >nul & taskkill /f /im mac-shell.exe & md $R\\tools & md $R\\assets & md $R\\target\\release & del $R\\out.txt" >/dev/null
for f in tools/{guard,common,backdrop,shot,toast}.ps1 tools/sample-notes.txt "tools/$n.ps1"; do put "$(cygpath -w "$PWD/$f")" "$R\\tools" | grep -i error; done
for f in assets/{Inter.ttf,folds-dark.png}; do put "$(cygpath -w "$PWD/$f")" "$R\\assets" | grep -i error; done
for f in config.default.toml Cargo.toml; do put "$(cygpath -w "$PWD/$f")" "$R" | grep -i error; done
put 'D:\codes\mac-shell\target\release\mac-shell.exe' "$R\\target\\release" | grep -i error
put 'D:\codes\mac-shell\assets\Inter.ttf' "$R\\target\\release" | grep -i error
printf '%s\r\n' "@powershell -NoProfile -ExecutionPolicy Bypass -File $R\\tools\\$n.ps1 $* > $R\\out.new 2>&1" "@move /y $R\\out.new $R\\out.txt >nul" > $H/runps.cmd
put "$W\\runps.cmd" 'C:\t' | grep -i error
"$V" controlvm $N setvideomodehint 1920 1200 32; sleep 6
r 'explorer C:\t\runps.cmd'
for i in $(seq 60); do sleep 5; r "if exist $R\\out.txt echo done" | grep -q done && break; done
r "type $R\\out.txt || type $R\\out.new"
"$V" controlvm $N setvideomodehint 1024 768 32; sleep 3
! r "type $R\\out.txt" | grep -q '^FAIL' && r "type $R\\out.txt" | grep -q '^PASS'
