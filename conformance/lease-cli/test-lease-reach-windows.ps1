#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check (E1.20-T01-S07, #0684, carrying #0589; D252 A14): how long `agentspace lease touch` waits for a stopped `windows/amd64` host
# to start. The one ssh connection it makes has 4 minutes there, where a Linux host's has 90 seconds, which test-lease-reach.ps1 shows. When the 4
# minutes are over, the touch says that the host is still starting and to touch it again (docs/lease-api.md, "agentspace lease touch" and "Output").
#
# EXPECTED TO FAIL against the programs of any release before v1.20, which end the ssh at 90 seconds. A v1.20 build MUST pass it.
#
# - It takes the real 4 minutes, and is a file of its own so that a run on several hosts can place it (docs/windows-tests.md, "The parts table").
#   The command's own limit in the harness is 7 minutes: the harness's default of 3 would end the touch first.
# - The lease's record is written whole into the throwaway home's state file, so no CA is needed. The ssh is a stand-in, never a real one, and
#   reaches no host: a `.cmd` that starts a child pwsh, which records its own process ID and start time and sleeps for 10 minutes.
# - The child MUST be gone afterwards, looked for by its ID and its start time together. One that is still there is ended by the handle that
#   was checked, since this check started it.
# - Every reason is masked, and prints a count or a name, never an alias, an ID or a path.
#
# A renew of a Windows lease goes the same way in the program, and its wait is shown by the Rust tests of agentspace-cli alone.
#
# Plants (docs/conformance.md, "E1.20-T01-S07's cases and plants"): each result names the plant it MUST fail on, as (plant rh<n>-<name>), or says
# (no plant: <why>).
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-lease-reach-windows.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')

Assert-ConformanceCanRun

$touch = 'lease-api.md#agentspace-lease-touch'
$outp = 'lease-api.md#output'
$state = 'state.md#what-a-recorded-touch-adds'
$id = '8d000000-0000-4000-8000-00000000000d'
$tag = 'hangwindows'
$warning = "agentspace lease touch: warning: The lease's host could not be reached: the host is still starting. Touch it again in a minute. Its proof of life is recorded on this machine only.`n"
$utf8 = [Text.UTF8Encoding]::new($false)

# The child a hang stand-in started, still running, as a Process that holds its handle, or $null when it is gone. $script:RwChild says whether it
# was ever there: 'none' when the stand-in recorded no child.
function Get-RwChild($Lab) {
  $script:RwChild = 'none'
  $file = Join-Path (Split-Path -Parent (Get-ConformanceSshTripwirePath -ConformanceHome $Lab)) "ssh-$tag-child.txt"
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return $null }
  $parts = ([IO.File]::ReadAllText($file)).Trim() -split ' '
  if ($parts.Count -ne 2 -or $parts[0] -cnotmatch '\A[0-9]+\z' -or $parts[1] -cnotmatch '\A[0-9]+\z') { return $null }
  $script:RwChild = 'recorded'
  $child = $null
  try {
    $child = [Diagnostics.Process]::GetProcessById([int]$parts[0])
    $null = $child.SafeHandle
    if ((-not $child.HasExited) -and $child.StartTime.ToFileTimeUtc() -eq [long]$parts[1]) { return $child }
  } catch { $null = $_ }
  if ($child) { $child.Dispose() }
  $null
}

# A stand-in for ssh that hangs for ten minutes in a child process of its own.
function New-RwHang($Lab) {
  $dir = Split-Path -Parent (Get-ConformanceSshTripwirePath -ConformanceHome $Lab)
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path $dir) | Out-Null
  $text = @(
    '$self = Get-Process -Id $PID',
    "[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'ssh-$tag-child.txt'), (`"`$PID `" + `$self.StartTime.ToFileTimeUtc()))",
    'Start-Sleep -Seconds 600') -join "`n"
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $dir "ssh-$tag-child.ps1")), $text + "`n", $utf8)
  $pwshExe = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
  New-ConformanceSshStandIn -ConformanceHome $Lab -Name $tag -Body @("`"$pwshExe`" -NoProfile -NonInteractive -File `"%~dp0ssh-$tag-child.ps1`"", 'exit /b 0')
}

$lab = New-ConformanceHome
[void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
try {
  $now = Get-CcNowSecond
  Add-CcRecord $lab ([ordered]@{
      id = $id; project = 'rhand'; state = 'ready'; platform = 'windows/amd64'; profile = 'agent-windows'; size = 'xl'
      ttl_seconds = 28800; created_at = (ConvertTo-CcTime $now.AddHours(-3)); expires_at = (ConvertTo-CcTime $now.AddHours(1))
      ssh = [ordered]@{ host_alias = "agentspace-rhand-$($id.Substring(0, 8))"; user = 'agent' }
    })

  # A touch whose ssh ends at once, for the document that the waiting one MUST print too.
  $quiet = Invoke-CcLease -Lab $lab -Arguments @('touch', $id)
  $want = if (Test-CcSuccess $quiet) { ConvertTo-CcCanonical (ConvertFrom-CcJson $quiet.Stdout) } else { '' }

  $hang = New-RwHang $lab
  $from = Get-CcNowSecond
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $run = Invoke-ConformanceProgram -Variable 'AGENTSPACE_CMD' -ConformanceHome $lab -Arguments @('lease', 'touch', $id) -Environment @{ AGENTSPACE_SSH_CMD = $hang } -TimeoutSeconds 420
  $sw.Stop()
  $took = $sw.Elapsed.TotalSeconds
  $child = Get-RwChild $lab
  $childWas = $script:RwChild
  $starts = (Get-ConformanceSshStandInCalls -ConformanceHome $lab -Name $tag).Count
  $record = Get-CcRecord $lab $id

  Test-Cc "$touch`: A touch of a ready windows/amd64 lease whose ssh hangs starts it once and ends it at the bound of 4 minutes, not before 235 seconds and not much after (plants rh8-no-bound, rh16-windows-has-linux-bound)" {
    if ($starts -ne 1) { return "The stand-in was started $starts time(s), not once." }
    if ($run.TimedOut) { return 'The touch did not end within 7 minutes.' }
    if ($took -lt 235 -or $took -gt 300) { return "The touch took $([int]$took) seconds, not about 240." }
    $true
  }
  Test-Cc "$touch`: That touch exits 0 and prints the document that a touch whose ssh ends at once prints (plant rh7-failure-fails)" {
    if (-not $want) { return "Setup: the quiet touch did not succeed: $(Format-CcRun $quiet)" }
    if ($run.ExitCode -ne 0) { return "The exit code was $($run.ExitCode), not 0." }
    $doc = ConvertFrom-CcJson $run.Stdout
    if (-not $doc -or (ConvertTo-CcCanonical $doc) -cne $want) { return 'The document is not the one the quiet touch printed.' }
    $true
  }
  Test-Cc "$outp`: That touch writes exactly one warning line to stderr, which says that the host is still starting and to touch it again in a minute (plants rh6-no-warning, rh17-old-words)" {
    $said = [string]$run.Stderr
    if ($said -ceq $warning) { return $true }
    if ($said -eq '') { return 'There is no warning on stderr.' }
    "Stderr is not exactly the one warning line: it is $($said.Length) characters and the line is $($warning.Length)."
  }
  Test-Cc "$state`: That touch is recorded all the same: the record's touched_at is the time at which the touch began, before its ssh (no plant: no plant of rh1 to rh17 changes the record)" {
    $at = if ($record) { [string]$record['touched_at'] } else { '' }
    if ($at -cnotmatch '\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z\z') { return 'The record has no touched_at that is a time.' }
    $late = ((ConvertFrom-CcTime $at) - $from).TotalSeconds
    if ($late -lt 0 -or $late -gt 60) { return "touched_at is $([int]$late) seconds after the touch began." }
    $true
  }
  Test-Cc "$touch`: The stand-in's whole process tree has ended with the touch: its own child, looked for by process ID and start time together, is gone (plant rh12-tree-left)" {
    if ($childWas -ceq 'none') { return 'The stand-in never recorded a child, so there was none to end.' }
    if ($child) { return 'The stand-in''s child was still running after the touch had ended.' }
    $true
  }
}
catch {
  Write-ConformanceResult -Name 'No unexpected error in test-lease-reach-windows' -Status FAIL -Reason ("It threw: " + ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '\s+', ' '))
}
finally {
  # A child that a failed run left is ended by the handle that its start time was checked on.
  try { $late = Get-RwChild $lab; if ($late) { $late.Kill(); $late.Dispose() } } catch { $null = $_ }
  Remove-ConformanceHome -ConformanceHome $lab
}
Exit-ConformanceRun
