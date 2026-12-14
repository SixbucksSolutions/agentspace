#Requires -Version 7
# A fixture of conformance/lease-cli/test-exit-codes.ps1 (E1.07-T01-S02, #0455; D165 R4a). A FAIL and a SKIPPED
# together, so the FAIL wins and the run MUST exit 1. It is never a case file: its name does not start with
# test-, so no sweep or runner takes it for one, and it calls only Write-ConformanceResult,
# Assert-ConformanceCanRun and Exit-ConformanceRun.
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'harness.ps1')
Write-ConformanceResult -Name 'fixture: The failed check' -Status FAIL -Reason 'A planted failure'
Write-ConformanceResult -Name 'fixture: The skipped check' -Status SKIPPED -Reason 'A planted skip'
Exit-ConformanceRun
