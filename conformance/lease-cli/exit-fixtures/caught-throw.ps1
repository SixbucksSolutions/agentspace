#Requires -Version 7
# A fixture of conformance/lease-cli/test-exit-codes.ps1 (E1.07-T01-S02, #0455; D165 R4a). A throw caught by the
# case's catch, which writes a FAIL as the case files do, so the run MUST exit 1. It is never a case file: its
# name does not start with test-, so no sweep or runner takes it for one, and it calls only
# Write-ConformanceResult, Assert-ConformanceCanRun and Exit-ConformanceRun.
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'harness.ps1')
try {
  Write-ConformanceResult -Name 'fixture: The check before the throw' -Status PASS
  throw 'A planted error'
} catch {
  Write-ConformanceResult -Name 'fixture: The check ran to its end without an unexpected error' -Status FAIL -Reason "The check hit an error: $($_.Exception.Message)"
}
Exit-ConformanceRun
