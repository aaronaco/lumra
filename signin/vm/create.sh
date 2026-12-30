#!/bin/bash
# Makes the test VM. Everything is in one folder; nothing here touches another VM.
# Remove it all: VBoxManage unregistervm lumra-signin --delete, then delete the folder.
set -e
V="/c/Program Files/Oracle/VirtualBox/VBoxManage.exe"; N=lumra-signin; D='D:\VMs\lumra-signin'
"$V" createvm --name $N --ostype Windows11_64 --basefolder "$D" --register
# One processor: VirtualBox runs on top of Windows' own hypervisor on this PC. With four, Windows hung for an hour with all
# of them busy, and with two even the firmware hung while it started the second one (VirtualBox 7.2.6).
# No network: Windows cannot fetch updates in the background, and nothing gets in or out.
"$V" modifyvm $N --memory 6144 --cpus 1 --firmware efi64 --tpm-type 2.0 --graphicscontroller vboxsvga --vram 128 \
  --nic1 none --audio-enabled off --usb-xhci on --mouse usbtablet --clipboard-mode disabled --drag-and-drop disabled --rtc-use-utc on
# No "--discard on" for the disk: with it, freeing space hung for minutes and stopped all writing (VirtualBox 7.2.6).
"$V" createmedium disk --filename "$D\\disk.vdi" --size 65536 --variant Standard
"$V" storagectl $N --name SATA --add sata --controller IntelAhci --portcount 4 --bootable on --hostiocache on
"$V" storageattach $N --storagectl SATA --port 0 --device 0 --type hdd --medium "$D\\disk.vdi" --nonrotational on
"$V" showvminfo $N --machinereadable | grep -E '^(name|memory|cpus|firmware|nic1|ostype|VMState|"SATA-0-0)'
