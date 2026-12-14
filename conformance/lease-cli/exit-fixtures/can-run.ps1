#Requires -Version 7
# A fixture of conformance/lease-cli/test-exit-codes.ps1 (E1.07-T01-S02, #0455; D165 R4a). A control: the
# cannot-run check told the host is Windows with a TEMP returns, and the run goes on to its PASS and exit 0. It
# is never a case file: its name does not start with test-, so no sweep or runner takes it for one, and it calls
# only Write-ConformanceResult, Assert-ConformanceCanRun and Exit-ConformanceRun.
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'harness.ps1')
Assert-ConformanceCanRun -IsWindowsHost $true -Temp 'a-temp-folder'
Write-ConformanceResult -Name 'fixture: The check after the cannot-run check' -Status PASS
Exit-ConformanceRun
