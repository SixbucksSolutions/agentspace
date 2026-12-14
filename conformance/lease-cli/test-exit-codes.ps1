#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check of the harness itself (E1.07-T01-S02, #0455; D165 R4 and R4a; docs/conformance.md,
# "Running the suite"): a run that prints a FAIL line MUST NOT exit 0. Each case runs one committed fixture of
# exit-fixtures/ in a child `pwsh -NoProfile -NonInteractive -File`, the same pwsh as this one, with its stdin
# closed, and reads that child's own exit code, never through a pipe or after a later command. Each case checks
# the exit code, every line of the child's stdout (its result lines, then its summary line) and that the child
# wrote nothing to stderr:
#   all-pass                        Two PASS: exit 0.
#   one-fail                        One FAIL among PASSes: exit 1.
#   caught-throw                    A throw caught by the case's catch, which writes a FAIL as the case files do: exit 1.
#   no-result                       No result counted: the "No check ran" FAIL, and exit 1.
#   skipped-alone                   One SKIPPED alone: exit 2.
#   fail-and-skipped                A FAIL and a SKIPPED: exit 1.
#   cannot-run-not-windows          Assert-ConformanceCanRun -IsWindowsHost $false: exactly one SKIPPED line naming
#                                   the host's platform, the summary, and exit 2.
#   cannot-run-not-windows-no-temp  The same with an empty -Temp: the platform comes first, so SKIPPED and exit 2.
#   cannot-run-no-temp              Assert-ConformanceCanRun -IsWindowsHost $true and an empty -Temp: exactly one
#                                   FAIL line, the summary, and exit 1.
#   cannot-run-default-temp         Assert-ConformanceCanRun -IsWindowsHost $true with no -Temp, so it reads its
#                                   default, $env:TEMP, in a child whose TEMP is removed: exactly one FAIL line,
#                                   the summary, and exit 1. The fixture makes, reads and writes no file, so the
#                                   child's TMP, which it keeps, is never used by it.
#   can-run                         A control: -IsWindowsHost $true with a TEMP returns, and the run goes on: exit 0.
# The fixtures pass the platform as a parameter, so every case runs, and means the same, on Windows and elsewhere:
# with -IsWindowsHost $true the check reads only TEMP, on any host.
# This file makes no home, runs no program under test, reads no AGENTSPACE_*_CMD variable and calls no
# Assert-ConformanceCanRun of its own, so it is platform-neutral and runs on linux/arm64 as on Windows.
#
# Its own exit: it ends with Exit-ConformanceRun, inside a try whose finally exits 1 when any FAIL was counted,
# so that a harness whose FAIL exits 0, the fault this file looks for, cannot make this file exit 0 too.
#
# The plant, x1-fail-exits-0 (conformance/lease-cli/plants/patches/x1.patch; conformance/lease-cli/plants/README.md):
# Exit-ConformanceRun's `if ($c['FAIL'] -gt 0) { exit 1 }` exits 0 instead. It changes the exit of the six fixtures
# that count a FAIL (one-fail, caught-throw, no-result, fail-and-skipped, cannot-run-no-temp,
# cannot-run-default-temp), and only those six cases carry its tag. The other five exit as before under it, so they
# carry none.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-exit-codes.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped. It takes about
# 10 seconds, most of it starting eleven children.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')

$sec = 'conformance.md#running-the-suite'
$tag = ' (plant x1-fail-exits-0)'
$fixtures = Join-Path $PSScriptRoot 'exit-fixtures'
$skipLine = '\ASKIPPED conformance\.md#the-harness: The harness can run on this host: The harness runs only on Windows, and this host is [^,]+ on [A-Za-z0-9]+, so this run is incomplete\z'
$noTempLine = 'FAIL conformance.md#the-harness: The harness can run on this host: TEMP is unset, empty or only whitespace, so the harness could not make a throwaway home under it'

# The eleven fixtures: each one's file name, its exit code, its stdout lines in order (a line that starts with \A
# is a pattern, every other line is exact text), whether plant x1 changes its exit, and, for one, the changes to
# its child's environment (Env; a $null value removes the variable).
$cases = @(
  @{ File = 'all-pass.ps1'; Exit = 0; X1 = $false; Lines = @('PASS fixture: The first check', 'PASS fixture: The second check', '2 passed, 0 failed, 0 skipped') }
  @{ File = 'one-fail.ps1'; Exit = 1; X1 = $true; Lines = @('PASS fixture: The first check', 'FAIL fixture: The second check: A planted failure', 'PASS fixture: The third check', '2 passed, 1 failed, 0 skipped') }
  @{ File = 'caught-throw.ps1'; Exit = 1; X1 = $true; Lines = @('PASS fixture: The check before the throw', 'FAIL fixture: The check ran to its end without an unexpected error: The check hit an error: A planted error', '1 passed, 1 failed, 0 skipped') }
  @{ File = 'no-result.ps1'; Exit = 1; X1 = $true; Lines = @('FAIL The run counted a result: No check ran', '0 passed, 1 failed, 0 skipped') }
  @{ File = 'skipped-alone.ps1'; Exit = 2; X1 = $false; Lines = @('SKIPPED fixture: The skipped check: A planted skip', '0 passed, 0 failed, 1 skipped') }
  @{ File = 'fail-and-skipped.ps1'; Exit = 1; X1 = $true; Lines = @('FAIL fixture: The failed check: A planted failure', 'SKIPPED fixture: The skipped check: A planted skip', '0 passed, 1 failed, 1 skipped') }
  @{ File = 'cannot-run-not-windows.ps1'; Exit = 2; X1 = $false; Lines = @($skipLine, '0 passed, 0 failed, 1 skipped') }
  @{ File = 'cannot-run-not-windows-no-temp.ps1'; Exit = 2; X1 = $false; Lines = @($skipLine, '0 passed, 0 failed, 1 skipped') }
  @{ File = 'cannot-run-no-temp.ps1'; Exit = 1; X1 = $true; Lines = @($noTempLine, '0 passed, 1 failed, 0 skipped') }
  @{ File = 'cannot-run-default-temp.ps1'; Exit = 1; X1 = $true; Env = [ordered]@{ TEMP = $null }; Lines = @($noTempLine, '0 passed, 1 failed, 0 skipped') }
  @{ File = 'can-run.ps1'; Exit = 0; X1 = $false; Lines = @('PASS fixture: The check after the cannot-run check', '1 passed, 0 failed, 0 skipped') }
)

# The pwsh that runs this file, so that every child runs the same one.
function Get-ExitCodesPwsh {
  $path = [Environment]::ProcessPath
  if ([string]::IsNullOrEmpty($path)) { $path = (Get-Process -Id $PID).Path }
  return $path
}

# Compares a child's stdout lines with the expected ones and returns $null when they agree, or a reason that names
# the first line that differs by its number alone: the child's text is never quoted.
function Compare-ExitCodesLines([string[]]$Got, [string[]]$Want) {
  for ($i = 0; $i -lt [Math]::Max($Got.Count, $Want.Count); $i++) {
    if ($i -ge $Got.Count) { return "printed a stdout that stops before line $($i + 1) of $($Want.Count)" }
    if ($i -ge $Want.Count) { return "printed $($Got.Count) stdout lines, not $($Want.Count)" }
    $ok = if ($Want[$i].StartsWith('\A')) { $Got[$i] -cmatch $Want[$i] } else { $Got[$i] -ceq $Want[$i] }
    if (-not $ok) { return "printed a stdout line $($i + 1) that is not the expected line" }
  }
  return $null
}

try {
  $pwsh = Get-ExitCodesPwsh
  if ([string]::IsNullOrEmpty($pwsh) -or -not (Test-Path -LiteralPath $pwsh -PathType Leaf)) { throw 'The pwsh that runs this file could not be found.' }
  foreach ($case in $cases) {
    $name = "${sec}: exit-fixtures/$($case.File) exits $($case.Exit) with its result lines and its summary line$(if ($case.X1) { $tag })"
    $fixture = Join-Path $fixtures $case.File
    if (-not (Test-Path -LiteralPath $fixture -PathType Leaf)) {
      Write-ConformanceResult -Name $name -Status FAIL -Reason 'The fixture is not in exit-fixtures/'
      continue
    }
    # The child's stdin is closed at once by Start-ConformanceProcess; its environment is this process's, with the
    # case's Env applied when it has one.
    $childEnv = if ($null -ne $case.Env) { $case.Env } else { [ordered]@{} }
    $r = Start-ConformanceProcess -FilePath $pwsh -Arguments @('-NoProfile', '-NonInteractive', '-File', $fixture) -ChildEnvironment $childEnv -TimeoutSeconds 120
    $problems = [System.Collections.Generic.List[string]]::new()
    if ($r.TimedOut) { $problems.Add('did not end within 120 seconds') }
    elseif ($r.ExitCode -ne $case.Exit) { $problems.Add("exited $($r.ExitCode), not $($case.Exit)") }
    $lines = @(($r.Stdout -replace "`r", '') -split "`n" | Where-Object { $_ -ne '' })
    $diff = Compare-ExitCodesLines -Got $lines -Want $case.Lines
    if ($null -ne $diff) { $problems.Add($diff) }
    if ($r.StderrBytes.Length -gt 0) { $problems.Add("wrote $($r.StderrBytes.Length) bytes to stderr") }
    if ($problems.Count -eq 0) { Write-ConformanceResult -Name $name -Status PASS }
    else { Write-ConformanceResult -Name $name -Status FAIL -Reason ('The child ' + ($problems -join '; ')) }
  }
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name "${sec}: test-exit-codes.ps1 ran to its end without an unexpected error" -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
}

# Exit-ConformanceRun is the harness under test. Should it exit 0 after a FAIL, this finally still exits 1.
try { Exit-ConformanceRun } finally { if ($global:ConformanceCounts['FAIL'] -gt 0) { exit 1 } }
