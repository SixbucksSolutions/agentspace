#Requires -Version 7
# A fixture of conformance/lease-cli/test-exit-codes.ps1 (E1.07-T01-S02, #0455; D165 R4a). The cannot-run check
# told the host is not Windows and TEMP is empty: the platform comes first, so one SKIPPED line, the summary and
# exit 2. It is never a case file: its name does not start with test-, so no sweep or runner takes it for one,
# and it calls only Write-ConformanceResult, Assert-ConformanceCanRun and Exit-ConformanceRun.
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'harness.ps1')
Assert-ConformanceCanRun -IsWindowsHost $false -Temp ''
# Reached only when the check did not end the run.
Write-ConformanceResult -Name 'fixture: The check after the cannot-run check' -Status PASS
Exit-ConformanceRun
