#Requires -Version 7
# The checks CI runs, on Windows: clippy with -D warnings, all host tests, the C++ protocol tests.
#   pwsh tools/ci.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location (Join-Path $root 'host')
try {
  cargo clippy --all-targets -- -D warnings; if ($LASTEXITCODE) { throw 'clippy failed' }
  cargo test; if ($LASTEXITCODE) { throw 'tests failed' }
} finally { Pop-Location }
& (Join-Path $root 'firmware\components\protocol\test\run_tests.ps1'); if ($LASTEXITCODE) { throw 'C++ tests failed' }
Write-Host 'ci: all green'
