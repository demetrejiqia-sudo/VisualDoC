# Показывает, сколько памяти сейчас занимает VisualDoC (сама программа + её процессы WebView2).
$main = Get-CimInstance Win32_Process -Filter "Name='visualdoc.exe'"
$wv = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'webview-exe-name=visualdoc\.exe' }
$rows = foreach ($c in @($main) + @($wv)) {
    if (-not $c) { continue }
    $pr = Get-Process -Id $c.ProcessId -ErrorAction SilentlyContinue
    if (-not $pr) { continue }
    $type = if ($c.Name -eq 'visualdoc.exe') {
        if ($c.CommandLine -match 'guardian') { 'guardian' } elseif ($c.CommandLine -match 'winkey') { 'winkey' } else { 'main' }
    } elseif ($c.CommandLine -match '--type=(\S+)') { $matches[1] } else { 'browser' }
    [pscustomobject]@{ Процесс = $type; 'Рабочий набор, МБ' = [math]::Round($pr.WorkingSet64 / 1MB, 1); 'Частная память, МБ' = [math]::Round($pr.PrivateMemorySize64 / 1MB, 1) }
}
$rows | Sort-Object 'Частная память, МБ' -Descending | Format-Table -AutoSize | Out-String
"ИТОГО: рабочий набор {0} МБ, частная память {1} МБ" -f [math]::Round(($rows | Measure-Object 'Рабочий набор, МБ' -Sum).Sum, 1), [math]::Round(($rows | Measure-Object 'Частная память, МБ' -Sum).Sum, 1)
