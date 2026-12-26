# mac-signin

An experiment, only for a virtual machine: a sign-in page for Windows 11 that looks like the lock screen of a Mac, with
the wallpaper, a glass clock, your picture, your name and a field for the PIN or the password.

It is a Windows "credential provider", which means it runs inside Windows' own sign-in screen. **Do not install this on a
real PC.** `vm/guest-setup.cmd` refuses to run outside VirtualBox.

## How it works

- The page is only for unlocking. When nobody is signed in yet, such as after a start of the PC, it does nothing.
- A password goes straight to Windows. A PIN goes to Windows' own PIN part, which checks it. What is typed is never
  written down, not even its length, and is wiped from memory right after.
- Windows' own ways to sign in stay. Esc, or a click on the line at the bottom, brings them back.
- Windows' own screen also takes over after three wrong tries, when Windows gives no answer, when it says anything other
  than "right" or "wrong", and when this program makes a mistake.
- Two crashes and it stays away for good, until `tries.txt` and `sends.txt` are deleted.
- The drawing comes from [mac-shell](../mac-shell) (`src/page.rs`), so both look the same.

One part is not documented by Microsoft: the PIN part only works with a kind of listener that Windows does not describe
(`C4A56475-D6F5-43E3-80AE-1AA99833CC05`). We hand it the one of the sign-in screen. An update of Windows can change that.

## Testing

`vm/vm.sh` has the controls for the test VM, `vm/all.sh` runs the tests: right and wrong PIN and password, three wrong
ones, Esc, clicks, and crashes on purpose. All of them press keys only inside the VM.

## State on 26 December 2026

In the test VM (Windows 11 build 26300, a local account): a right PIN, a wrong and then a right one, and the same with a
password unlock it. Three wrong ones, Esc, a click on the bottom line, two crashes at the start and two while signing in
all lead to Windows' own sign-in. After signing out or a restart the page does not come, because nobody is signed in.
With the policy `NoLockScreen` Win+L goes straight to the page, without Windows' clock picture before it.

After Esc Windows shows whichever of its own ways to sign in was used last, so that can be the password box.

Not tested: a Microsoft account, a PIN kept in the PC's security chip (TPM), another screen plugged in while locked,
face or fingerprint, and an update of Windows.

Before this could go on a real PC, everything has to move from `C:\mac-signin` to `C:\Program Files`. The sign-in screen
has all rights, so nobody but an administrator may be able to change the files it loads.
