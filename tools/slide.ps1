# Moves the mouse of the test VM, never the real one: a click at the first place, then in a straight line to the second one.
param([int]$X, [int]$Y, [int]$ToX, [int]$ToY, [int]$Steps = 12, [int]$Pause = 12, [switch]$NoClick)
$m = (New-Object -ComObject VirtualBox.VirtualBox).FindMachine('lumra-signin'); $s = New-Object -ComObject VirtualBox.Session
$m.LockMachine($s, 1)
try {
    $mouse = $s.Console.Mouse
    foreach ($b in $(if ($NoClick) { , 0 } else { 0, 1, 0 })) { $mouse.PutMouseEventAbsolute($X + 1, $Y + 1, 0, 0, $b); Start-Sleep -Milliseconds 150 }
    Start-Sleep -Milliseconds 500
    foreach ($i in 1..$Steps) {
        $mouse.PutMouseEventAbsolute($X + 1 + [int](($ToX - $X) * $i / $Steps), $Y + 1 + [int](($ToY - $Y) * $i / $Steps), 0, 0, 0)
        Start-Sleep -Milliseconds $Pause
    }
} finally { $s.UnlockMachine() }
