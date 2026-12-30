#!/bin/bash
# The tests of signin.exe inside the VM, in this order: tool.sh [names]. Needs `pack` first. Each says PASS or FAIL.
cd "$(dirname "$0")/.." && . vm/vm.sh
check() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1 (is $2, not $3)"; fi; }
is() { open && echo open || echo locked; }
has() { glog 2>/dev/null | grep -c "$1"; }
where() { shot where; python D:/codes/lumra/signin/vm/where.py where | tr -d '\r'; }
lock() { unlock >/dev/null || exit 1; keys 2a aa; sleep 1; winl; }
status() { gcmd "$O\\signin.exe status" | cut -d: -f1; }
ID='{5B0E6C52-7C1D-4F0A-9A53-1F6F0F6F7A11}'; AUTH='HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Cred*'
direct() { gcmd 'reg query HKLM\SOFTWARE\Policies\Microsoft\Windows\Personalization' 2>/dev/null | grep -c 'NoLockScreen.*0x1'; }
# Our page by itself, or Windows' own box after a key at the clock picture. Both wait for it.
page() { for i in $(seq 20); do [ $(has ' page [0-9]') -gt 0 ] && { sleep 1; echo yes; return; }; sleep 1; done; echo no; }
own() { for i in $(seq ${1:-15}); do case $(where) in p*) echo yes; return;; esac; [ $((i % 4)) = 3 ] && space; sleep 1; done; echo no; }
pin() { typefile pin.txt; sleep 1; enter; sleep 5; }

t_install() { unlock >/dev/null; root 'C:\t\pack\signin.exe install pin --straight' >/dev/null; check 'it is on after installing' "$(status)" on; check 'Windows shows no clock picture before it' $(direct) 1; }
t_rights() { check 'a normal program can change nothing: the add-on, a new file, the font, the folder, its entry' $(gcmd "echo x>$O\\lumra_signin.dll& echo x>$O\\new.txt& del $O\\Inter.ttf& ren $O other& reg delete HKLM\\SOFTWARE\\Classes\\CLSID\\$ID /f" 2>&1 | grep -ci denied) 5; }
t_on() { behave pin; lock; check 'Win+L goes straight to our page' $(page) yes; pin; check 'and the PIN unlocks' $(is) open; }
t_off() { unlock >/dev/null; root "$O\\signin.exe off" >/dev/null; check 'it says it is off' "$(status)" off; check "Windows' clock picture is back" $(direct) 0; behave pin; lock; check "locking shows Windows' own sign-in" $(own) yes; check 'Windows did not even ask us' $(has 'asked for') 0; unlock; root "$O\\signin.exe on" >/dev/null; check 'on again' "$(status)" on; }
t_freeze() { behave freeze; lock; check 'our page is there and freezes' $(page) yes; local s=$SECONDS; esc; check "Windows' own sign-in comes back by itself" $(own 25) yes; echo "      after $((SECONDS-s)) s"; shot t-freeze-own; check 'the watcher did it' $(has 'is frozen') 1; check 'it says that it stays away' "$(status)" 'stays away'; lock; check "locking again shows Windows' own" $(own) yes; unlock; root "$O\\signin.exe on" >/dev/null; check 'on lets it try again' "$(status)" on; }
t_lost() { unlock >/dev/null; root "ren $O gone" >/dev/null; lock; check "without our folder Windows' own sign-in is there" $(own) yes; unlock; check 'and unlocks' $(is) open; root 'ren C:\Progra~1\gone lumra-signin' >/dev/null; }
t_remove() { behave pin; lock; check 'our page is on the screen' $(page) yes; root "$O\\signin.exe remove"; check 'the folder is gone' $(gcmd 'dir /b C:\Progra~1' | grep -c lumra-signin) 0
  check 'so are all entries' $(gcmd "reg query HKLM\\SOFTWARE\\Classes\\CLSID\\$ID & reg query HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\lumra-signin" 2>/dev/null | grep -c HKEY) 0
  check 'and the one that Windows asks' $(gcmd 'reg query HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication /s /f 5B0E6C52 /k' 2>/dev/null | grep -c HKEY) 0
  check 'and the Start menu entry' $(gcmd 'dir /s /b C:\ProgramData\Microsoft\Windows\*.lnk' 2>/dev/null | grep -ci 'lumra sign') 0; check "Windows' clock picture is back" $(direct) 0
  pin; check 'the page that was still open unlocks' $(is) open; lock; check "after that Windows' own sign-in is there" $(own) yes; unlock; }
for t in ${@:-install rights on off freeze lost remove}; do s=$SECONDS; t_$t; echo "      $t: $((SECONDS-s)) s"; done
