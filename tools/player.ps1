# For test-island.ps1: a player with two silent songs that Windows lists like any other. Needs Windows PowerShell 5.1.
param([string]$Dir)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime, System.Drawing
foreach ($t in 'Windows.Media.Playback.MediaPlayer,Windows.Media', 'Windows.Media.Playback.MediaPlaybackList,Windows.Media', 'Windows.Media.Playback.MediaPlaybackItem,Windows.Media', 'Windows.Media.Core.MediaSource,Windows.Media', 'Windows.Storage.StorageFile,Windows.Storage', 'Windows.Storage.Streams.RandomAccessStreamReference,Windows.Storage.Streams') { [void][type]::GetType("$t,ContentType=WindowsRuntime", $true) }
$wait = [WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function File($p) { $t = $wait.MakeGenericMethod([Windows.Storage.StorageFile]).Invoke($null, @([Windows.Storage.StorageFile]::GetFileFromPathAsync($p))); $t.Wait(); $t.Result }
# three minutes of silence
$n = 8000 * 187; $w = New-Object IO.BinaryWriter ([IO.File]::Create("$Dir\quiet.wav"))
$w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int]($n + 36)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]8000); $w.Write([int]8000); $w.Write([int16]1); $w.Write([int16]8); $w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]$n)
$b = New-Object byte[] $n; for ($i = 0; $i -lt 4096; $i++) { $b[$i] = 128 }; for ($i = 4096; $i -lt $n; $i *= 2) { [Array]::Copy($b, 0, $b, $i, [Math]::Min($i, $n - $i)) }; $w.Write($b); $w.Close()
$list = New-Object Windows.Media.Playback.MediaPlaybackList
$add = [Collections.Generic.ICollection[Windows.Media.Playback.MediaPlaybackItem]].GetMethod('Add') # PowerShell itself sees no methods on this list
$songs = @('Glass Houses', 'The Quiet Ones', [Drawing.Color]::OrangeRed, [Drawing.Color]::MediumVioletRed), @('A Rather Long Name for a Song Without Any Sound', 'Nobody and the Silence', [Drawing.Color]::DeepSkyBlue, [Drawing.Color]::MidnightBlue)
for ($i = 0; $i -lt 2; $i++) {
    $s = $songs[$i]; $p = New-Object Drawing.Bitmap 480, 360; $g = [Drawing.Graphics]::FromImage($p); $r = New-Object Drawing.Rectangle 0, 0, 480, 360
    $g.FillRectangle((New-Object Drawing.Drawing2D.LinearGradientBrush $r, $s[2], $s[3], 45.0), $r); $g.SmoothingMode = 'AntiAlias'; $g.FillEllipse([Drawing.Brushes]::White, 180, 120, 120, 120); $g.Dispose(); $p.Save("$Dir\cover$i.png"); $p.Dispose()
    $item = New-Object Windows.Media.Playback.MediaPlaybackItem ([Windows.Media.Core.MediaSource]::CreateFromStorageFile((File "$Dir\quiet.wav")))
    $d = $item.GetDisplayProperties(); $d.Type = 'Music'; $d.MusicProperties.Title = $s[0]; $d.MusicProperties.Artist = $s[1]; $d.Thumbnail = [Windows.Storage.Streams.RandomAccessStreamReference]::CreateFromFile((File "$Dir\cover$i.png"))
    $item.ApplyDisplayProperties($d); $one = New-Object object[] 1; $one[0] = $item.PSObject.BaseObject; [void]$add.Invoke($list.Items.PSObject.BaseObject, $one)
}
$m = New-Object Windows.Media.Playback.MediaPlayer; $m.Source = $list; $m.Play()
'playing' | Set-Content "$Dir\playing.txt"
$t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt 90 -and -not (Test-Path "$Dir\stop.txt")) { Start-Sleep -Milliseconds 200 }
$m.Dispose()
