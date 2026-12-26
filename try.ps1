# Shows what the app does on Windows when it is started normally.
param($App)
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
$p = Start-Process -PassThru $App
Start-Sleep 20
$p.Refresh()
"Running: $(-not $p.HasExited)  Window: '$($p.MainWindowTitle)'  Answers: $($p.Responding)"
Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | ForEach-Object { $_.CommandLine.Substring(0, [Math]::Min(700, $_.CommandLine.Length)) }
Get-NetTCPConnection -State Listen | Where-Object LocalPort -eq 9222 | Format-List LocalAddress, LocalPort
Get-ChildItem "$env:LOCALAPPDATA\io.github.sixeffs.reqzap" -Recurse -Filter DevToolsActivePort -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName; Get-Content $_.FullName }
try { (Invoke-WebRequest -UseBasicParsing http://127.0.0.1:9222/json/version).Content } catch { "$_" }
Get-WinEvent -LogName Application -MaxEvents 15 | Where-Object Message -match reqzap | Format-List Message
Stop-Process -Id $p.Id
Start-Sleep 3
