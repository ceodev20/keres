param(
  [string[]]$Engines = @("chromium", "gecko", "camoufox")
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
Push-Location (Join-Path $repo "src-tauri")
try {
  foreach ($engine in $Engines) {
    Write-Host "=== engine: $engine ==="
    $env:KERES_TEST_LAB = "1"
    $env:KERES_TEST_LAB_ENGINES = $engine
    $env:KERES_LIVE_SMOKE = "1"
    $env:KERES_TEST_TASK_LIVE = "1"
    $env:KERES_SMOKE_ENGINE = $engine
    cargo test lab::live::lab_matrix_runs_against_real_engines_when_enabled -- --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "lab failed for $engine" }
    cargo test human::live_smoke::live_record_replay_contract -- --ignored --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "record/replay smoke failed for $engine" }
  }
} finally {
  Pop-Location
}
