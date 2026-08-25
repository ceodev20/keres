# run-detached.ps1 — launch a long command FULLY detached so the calling
# shell returns instantly. Uses WMI Win32_Process.Create: the child is not
# attached to this console/job and does not inherit our stdio handles.
# Output lands in %TEMP%\opencode\<name>.log (stdout+stderr combined).
#
# Launch:
#   powershell -File run-detached.ps1 -Name agent-tests -WorkDir src-tauri -CmdArgs "cargo test --lib agent::"
# Poll:
#   powershell -File run-detached.ps1 -Status agent-tests
param(
  [string]$Name,
  [string]$CmdArgs = "",
  [string]$WorkDir = (Get-Location).Path,
  [switch]$Status
)
$ErrorActionPreference = "Stop"
$dir = Join-Path $env:TEMP "opencode"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$outLog = Join-Path $dir "$Name.log"
$pidFile = Join-Path $dir "$Name.pid"

if ($Status) {
  if (-not (Test-Path $outLog)) { Write-Host "no log for '$Name'"; exit 1 }
  $running = $false
  if (Test-Path $pidFile) {
    $procId = Get-Content $pidFile
    $proc = Get-Process -Id $procId -ErrorAction SilentlyContinue
    # cmd wrapper alive means still running
    $running = $null -ne $proc
    if (-not $running) {
      # fall back: look for any cargo/rustc child still writing? treat as done
    }
    Write-Host "pid=$procId running=$running exitlog=see tail"
  }
  Write-Host "--- tail ($outLog)"
  Get-Content $outLog -Tail 30 -ErrorAction SilentlyContinue
  if ($running) { exit 2 }
  # Done marker written by the cmd wrapper on completion.
  if (Test-Path "$outLog.done") {
    Write-Host "done: $(Get-Content "$outLog.done")"
    exit 0
  }
  Write-Host "process gone (check tail above)"
  exit 0
}

Remove-Item $outLog -Force -ErrorAction SilentlyContinue
Remove-Item "$outLog.done" -Force -ErrorAction SilentlyContinue
# No quotes around <cmd>: cmd /c quote-stripping rules mangle multi-quote
# tails. Our commands are plain token sequences (cargo/npm), so this is safe.
$wrapper = 'cmd /c ' + $CmdArgs + ' > "' + $outLog + '" 2>&1 & call echo %^ERRORLEVEL% > "' + "$outLog.done" + '"'
$result = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{
  CommandLine = $wrapper
  CurrentDirectory = $WorkDir
}
if ($result.ReturnValue -ne 0) { throw "Win32_Process.Create failed: $($result.ReturnValue)" }
Set-Content -Path $pidFile -Value $result.ProcessId
Write-Host "detached '$Name' pid=$($result.ProcessId) log=$outLog"
