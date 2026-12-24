# Memory, CPU and size of Nadavoria. Starts the release build with empty data unless -ProcessId is given.
param([int]$ProcessId, [int]$Wait = 8, [int]$Seconds = 20, [string]$Exe = "$PSScriptRoot\..\target\release\nadavoria.exe")
$ErrorActionPreference = 'Stop'
$started = $null
if (-not $ProcessId) {
    $data = Join-Path $env:TEMP "nadavoria-measure-$PID"
    $old = $env:NADA_DATA
    $env:NADA_DATA = $data
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $started = Start-Process $Exe -PassThru
    while (-not $started.HasExited -and $started.MainWindowHandle -eq 0) { Start-Sleep -Milliseconds 10; $started.Refresh() }
    "start to window: $($clock.ElapsedMilliseconds) ms"
    $env:NADA_DATA = $old
    $ProcessId = $started.Id
    Start-Sleep $Wait
}
function Get-Tree([int]$Id) {
    $Id
    Get-CimInstance Win32_Process -Filter "ParentProcessId=$Id" | ForEach-Object { Get-Tree $_.ProcessId }
}
$ids = @(Get-Tree $ProcessId)
$private = 0
Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess } | ForEach-Object { $private += $_.WorkingSetPrivate }
$before = (Get-Process -Id $ids | Measure-Object CPU -Sum).Sum
Start-Sleep $Seconds
$after = (Get-Process -Id $ids | Measure-Object CPU -Sum).Sum
"processes: $($ids.Count)"
"private working set: {0:N1} MB" -f ($private / 1MB)
"cpu: {0:N2} % of one core over $Seconds s" -f (($after - $before) / $Seconds * 100)
"exe: {0:N1} MB" -f ((Get-Item (Get-Process -Id $ProcessId).Path).Length / 1MB)
if ($started) { Stop-Process -Id $started.Id; $started.WaitForExit(); Remove-Item -Recurse -Force $data }
