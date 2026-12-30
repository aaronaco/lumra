#!/bin/bash
# Sets up Windows in the test VM without questions. The account only exists in there.
set -e
V="/c/Program Files/Oracle/VirtualBox/VBoxManage.exe"; N=lumra-signin; D='D:\VMs\lumra-signin'
ISO="$D\\Windows11_Client_x64_en-us_26300_9457.iso"
[ "$(cat /d/VMs/lumra-signin/iso.sha256)" = BD4307DF32BC8AF33B39CCECB1174AEB345386630F89A2B86C7A4E36B55EA650 ] || { echo "the checksum of the ISO is wrong"; exit 1; }
"$V" unattended install $N --iso="$ISO" --user=tester --full-user-name="Test User" --user-password-file="$D\\password.txt" \
  --admin-password-file="$D\\password.txt" --install-additions --locale=en_US --country=US --time-zone=UTC --hostname=lumra-signin.test \
  --image-index="${1:?which Windows edition}" --start-vm=headless
