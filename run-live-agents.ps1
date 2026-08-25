# Stage 21 live agent gates: real headless Chromium, serialized.
$env:KERES_TEST_AGENT_LIVE = "1"
Set-Location "C:\Users\Administrator\Desktop\keres\src-tauri"
cargo test --lib agent::live -- --test-threads=1
$code = $LASTEXITCODE
Set-Content -Path (Join-Path $env:TEMP "opencode\live-gate.done") -Value $code
exit $code
