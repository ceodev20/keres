# Frontend gate chain: lint → typecheck → format:check → tests → build.
# Writes a .done marker with the final exit code for run-detached.ps1 -Status.
$ErrorActionPreference = "Continue"
$dir = Join-Path $env:TEMP "opencode"
$log = Join-Path $dir "fe-gates.log"
$done = "$log.done"
Set-Content -Path $log -Value ""
$overall = 0
$steps = @(
  @{ name = "lint";          cmd = "npm run lint" },
  @{ name = "typecheck";     cmd = "npm run typecheck" },
  @{ name = "format:check";  cmd = "npm run format:check" },
  @{ name = "test";          cmd = "npm run test" },
  @{ name = "build";         cmd = "npm run build" }
)
foreach ($step in $steps) {
  Add-Content $log "`n===== $($step.name) ====="
  $out = & cmd /c "$($step.cmd) 2>&1"
  $code = $LASTEXITCODE
  $out | Add-Content $log
  Add-Content $log "----- exit=$code"
  if ($code -ne 0) { $overall = $code; Add-Content $log "STOPPING at $($step.name)" ; break }
}
Add-Content $log "OVERALL=$overall"
Set-Content -Path $done -Value $overall
exit $overall
