# Times Windows' own file search with the same words as mac-shell's: cargo test --release how_fast -- --ignored --nocapture
# Prints only numbers, no names of files. "anywhere" is the kind mac-shell does, "beginnings" is the kind Windows' index is made for.
param([int]$Times = 10)
$c = New-Object -ComObject ADODB.Connection; $c.Open("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';")
function Middle($sql) {
    $t = 1..$Times | ForEach-Object { $w = [Diagnostics.Stopwatch]::StartNew(); $r = $c.Execute($sql); while (-not $r.EOF) { $r.MoveNext() }; $w.Elapsed.TotalMilliseconds }
    @($t | Sort-Object)[[int][Math]::Floor($Times / 2)]
}
$from = "SELECT TOP 9 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:' AND"
foreach ($q in 're', 'report', 'readme', '.pdf', 'school report', 'zzzzzz') {
    $words = $q -split ' '
    $any = ($words | ForEach-Object { "System.FileName LIKE '%$_%'" }) -join ' AND '
    $begin = ($words | ForEach-Object { "CONTAINS(System.FileName,'`"$($_.TrimStart('.'))*`"')" }) -join ' AND '
    '{0,-14} anywhere {1,6:n1} ms   beginnings {2,6:n1} ms' -f $q, (Middle "$from $any"), (Middle "$from $begin")
}
$c.Close()
