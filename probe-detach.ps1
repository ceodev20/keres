$ErrorActionPreference = "Stop"
$dir = Join-Path $env:TEMP "opencode"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$log = Join-Path $dir "probe.log"
Remove-Item $log -Force -ErrorAction SilentlyContinue
# NOTE: no outer quotes around the command; redirections live INSIDE cmd /c
$wrapper = 'cmd /c ver > "' + $log + '" 2>&1'
$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{
  CommandLine = $wrapper
  CurrentDirectory = "C:\Windows"
}
Write-Host "ret=$($r.ReturnValue) pid=$($r.ProcessId)"
Start-Sleep -Seconds 2
if (Test-Path $log) { Write-Host "--- log:"; Get-Content $log } else { Write-Host "NO LOG" }
