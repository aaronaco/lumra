# A click inside the test VM, at a place in points of its screen. Never the real mouse.
param([int]$X, [int]$Y)
$m = (New-Object -ComObject VirtualBox.VirtualBox).FindMachine('lumra-signin'); $s = New-Object -ComObject VirtualBox.Session
$m.LockMachine($s, 1)
try { foreach ($b in 0, 1, 0) { $s.Console.Mouse.PutMouseEventAbsolute($X + 1, $Y + 1, 0, 0, $b); Start-Sleep -Milliseconds 120 } } finally { $s.UnlockMachine() }
