#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what keeps `agentspace-operator guard` from stopping a host by one wrong read of the leases
# (docs/operator.md, "guard", steps 3 and 6; docs/state.md, "Replacing a file"; docs/conformance.md, "E1.20-T01-S11's cases
# and plants"). E1.20-T01-S11, #0691.
#
# On Windows a file that another program replaces is not there for a moment, with that program's temporary file beside it.
# A read that fell into it was "no leases" before v1.20, by which every running host is due.
#
# Cases:
#   A1  The first read holds no lease, and a lease is there when the host is decided again: only the other host is stopped.
#   A2  The leases cannot be read again: this run stops no host, sends none its horizon and says so, for each due host.
#   A3  Another program holds the lease state lock for longer than the 30 seconds it is waited for: the same.
#   B1  leases.json is missing with a new temporary file beside it: it could not be read, and no call is made.
#   B2  The same, and the file comes after a second: the run goes on with its leases.
#   B3  The same with a temporary file an hour old, which a killed writer left: the file does not exist, said at once.
#
# How the moment is made: the stand-in `aws` puts another leases.json in place as it answers describe-instances, which is
# after the first read and before a stop; and for B a case leaves the folder as a writer has it in the middle of its rename.
#
# Each case that a plant fails carries its tag in the form scripts\plant-verdict.ps1 reads
# (conformance\operator\plants\README.md, "The v1.20 guard read plants"):
#   ga1-stops-by-one-read, ga2-stops-unread, ga3-takes-no-lock  The second decision.
#   ga4-replaced-is-missing, ga5-stale-counts                   What a missing file is taken for.
#
# NOT SHOWN HERE: the rename itself, which the tests of crates/agentspace-state run under load.
#
# SAFETY. As test-unmet-guard.ps1: a throwaway home, stand-ins for `aws`, `ssh` and `scp`, made-up IDs, and every write and
# delete inside the home. The only thread it starts is a timer of its own that renames one file of the home.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-guard-again.ps1
. (Join-Path $PSScriptRoot 'host-guard-common.ps1')

$ErrorActionPreference = 'Stop'
$hex = '0123456789abcdef0123456789abcdef'

Invoke-HostFile -FileName 'test-guard-again.ps1' -Body {
  param($fx)
  $idBox = $script:IdBox
  $i1 = Get-GdId 1; $i2 = Get-GdId 2
  $g = 'operator.md#guard'
  $boxStopped = New-GdInstance -Id $idBox -State 'stopped'
  $rec = { param([string]$Project, [string]$Id) New-HostRecord -Project $Project -InstanceId $Id }
  $launch = Get-GdAgo 240
  $path = Get-GdLeasesPath
  $temporary = Join-Path $fx.H.StateDir "leases.json.$hex.tmp"
  $other = Join-Path $fx.H.StateDir 'the-next-leases.json'
  $script:GaWriter = $null
  $script:GaWaited = 0

  # The registry of the box, agentspace and gamma, the last two running and due by their launch alone, and what the
  # answer of describe-instances puts in place of leases.json as it comes.
  $seed = {
    param([string]$Meanwhile = '')
    Set-HostsRecords @((New-BoxRecord $idBox), (& $rec 'agentspace' $i1), (& $rec 'gamma' $i2))
    $step = New-Step (New-GdDescribeDoc -Instance @($boxStopped, (New-GdInstance -Id $i1 -Launch $launch), (New-GdInstance -Id $i2 -Launch $launch)))
    if ($Meanwhile) {
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $fx.H -Path $other), $Meanwhile)
      $step.moveFrom = $other
      $step.moveTo = $path
    }
    Set-AwsScenario @{ 'ec2 describe-instances' = @($step) }
  }
  $describe = Get-GdCallDescribe @($idBox, $i1, $i2)
  # What a run that could not read the leases again says of each due host, and logs.
  $unread = { param([string]$Project, [string]$Why) "agentspace: Host '$Project': It is not stopped, since its leases could not be read again right before: $Why" }

  # ============ A1: a lease that the first read did not show ============
  $expires = Get-GdAhead 90 11
  $lease = New-GdLease agentspace ready -Expires $expires
  $with = '{"version":0,"leases":[' + $lease + ']}' + "`n"
  Test-GuardCase -Name "${g}: A1 a due host whose lease is there when it is decided again is not stopped and gets that lease's horizon; the other due host is stopped (plant ga1-stops-by-one-read)" -Expect @{
    Exit = 0
    Stderr = (Join-Lines @((Get-GdProgressStopping 'gamma' $i2), (Get-GdClosing 3 2 1 0)))
    Calls = @($describe, (Get-CallStop $i2), (Get-GdCallSend $i1), (Get-GdCallRead $i1))
    Check = { param($run, $started)
      Get-GdLogProblems -Run $run -Started $started -Body @((Get-GdLineStopped 'gamma' $launch))
      Get-GdSendProblems -Expected @{ $i1 = $expires } -Run $run -Started $started
      $script:GdBefore.Leases = [Text.Encoding]::UTF8.GetBytes($with) } } -Setup {
    Set-GdLeases @()
    & $seed $with
  }

  # ============ A2: leases that cannot be read again ============
  Test-GuardCase -Name "${g}: A2 leases that cannot be read again stop no host in that run, send no horizon, and fail the part of each due host (plants ga1-stops-by-one-read, ga2-stops-unread)" -Expect @{
    Exit = 1
    Calls = @(, $describe)
    Check = { param($run, $started)
      Get-GdStderrProblems -Stderr $run.Stderr -Want @(
        ('re:^' + [regex]::Escape((& $unread 'agentspace' '')) + '.+\.$'), ('re:^' + [regex]::Escape((& $unread 'gamma' '')) + '.+\.$'),
        (Get-GdClosing 3 2 0 0), (Get-GdFailedCount 2 3))
      Get-GdLogProblems -Run $run -Started $started -Body @('re:^host=agentspace failed step=leases reason=It is not stopped, .+$', 're:^host=gamma failed step=leases reason=It is not stopped, .+$')
      $script:GdBefore.Leases = [Text.Encoding]::UTF8.GetBytes('not json') } } -Setup {
    Set-GdLeases @()
    & $seed 'not json'
  }

  # ============ A3: a lease state lock that cannot be had ============
  $busy = 'another program holds the lease state lock.'
  try {
    Test-GuardCase -Name "${g}: A3 a lease state lock that another program holds past the 30 seconds it is waited for stops no host in that run, and it is waited for once (plants ga1-stops-by-one-read, ga2-stops-unread, ga3-takes-no-lock)" -Expect @{
      Exit = 1
      Stderr = (Join-Lines @((& $unread 'agentspace' $busy), (& $unread 'gamma' $busy), (Get-GdClosing 3 2 0 0), (Get-GdFailedCount 2 3)))
      Calls = @(, $describe)
      Check = { param($run, $started)
        if ($run.Elapsed -lt 29 -or $run.Elapsed -gt 55) { "The run took $([int]$run.Elapsed) seconds, not some 30" }
        Close-GdHolds } } -Setup {
      Set-GdLeases @()
      & $seed
      Hold-GdLock (Join-Path $fx.H.StateDir 'leases.lock')
      $script:GdLeaseLockHeldByCase = $true
    }
  } finally { $script:GdLeaseLockHeldByCase = $false }

  # ============ B: a lease state file that is being replaced ============
  $missing = "agentspace: The lease state file $path cannot be read: the file does not exist."
  $writeTemporary = { param([DateTime]$At)
    New-HomeFolder $fx.H.StateDir
    $t = Assert-ConformancePath -ConformanceHome $fx.H -Path $temporary
    [IO.File]::WriteAllText($t, $with)
    [IO.File]::SetLastWriteTimeUtc($t, $At) }
  $wipe = { Remove-HomePath $temporary; Remove-HomePath $other }

  Test-GuardCase -Name "${g}: B1 a lease state file that is not there while a writer's new temporary file is could not be read: the run makes no call, and does not say that the file does not exist (plant ga4-replaced-is-missing)" -Expect @{
    Exit = 1
    Calls = @()
    Check = { param($run, $started)
      $script:GaWaited = $run.Elapsed
      Get-GdStderrProblems -Stderr $run.Stderr -Want @('re:^' + [regex]::Escape("agentspace: The lease state file $path cannot be read: ") + '.+\.$')
      if ($run.Stderr.Contains('does not exist')) { 'Stderr says that the file does not exist' }
      Get-GdLogProblems -Run $run -Started $started -Body @('re:^failed step=leases reason=The lease state file .+$')
      & $wipe } } -Setup {
    & $seed
    & $writeTemporary ([DateTime]::UtcNow)
  }

  Test-GuardCase -Name "${g}: B2 a lease state file that comes back within a second is read as it then is: its lease explains its host (plant ga4-replaced-is-missing)" -Expect @{
    Exit = 0
    Stderr = (Join-Lines @((Get-GdProgressStopping 'gamma' $i2), (Get-GdClosing 3 2 1 0)))
    Calls = @($describe, (Get-CallStop $i2), (Get-GdCallSend $i1), (Get-GdCallRead $i1))
    Check = { param($run, $started)
      $null = $script:GaWriter.Ps.EndInvoke($script:GaWriter.Async)
      $script:GaWriter.Ps.Dispose()
      Get-GdLogProblems -Run $run -Started $started -Body @((Get-GdLineStopped 'gamma' $launch))
      $script:GdBefore.Leases = [Text.Encoding]::UTF8.GetBytes($with)
      & $wipe } } -Setup {
    & $seed
    & $writeTemporary ([DateTime]::UtcNow)
    # The writer goes on once the guard has begun, which its lock's file shows, and a second later.
    $ps = [powershell]::Create()
    [void]$ps.AddScript({
        param($from, $to, $begun)
        $until = [DateTime]::UtcNow.AddSeconds(30)
        while (-not [IO.File]::Exists($begun) -and [DateTime]::UtcNow -lt $until) { [Threading.Thread]::Sleep(5) }
        [Threading.Thread]::Sleep(1000)
        [IO.File]::Move($from, $to, $true)
      }).AddArgument((Assert-ConformancePath -ConformanceHome $fx.H -Path $temporary)).AddArgument((Assert-ConformancePath -ConformanceHome $fx.H -Path $path)).AddArgument((Get-GdLockPath))
    $script:GaWriter = [pscustomobject]@{ Ps = $ps; Async = $ps.BeginInvoke() }
  }

  Test-GuardCase -Name "${g}: B3 a temporary file that nobody wrote to for an hour counts for nothing: the file does not exist, with no wait for it (plant ga5-stale-counts)" -Expect @{
    Exit = 1
    Stderr = (Join-Lines @($missing))
    Calls = @()
    Check = { param($run, $started)
      # B1 waited 2 seconds for the file and is otherwise the same run, on the same host a moment before.
      if ($run.Elapsed -gt $script:GaWaited - 1) { "The run took $([Math]::Round($run.Elapsed, 1)) seconds and B1's $([Math]::Round($script:GaWaited, 1)), so it may have waited too" }
      Get-GdLogProblems -Run $run -Started $started -Body @((Get-GdLineRunFailed 'leases' ($missing -replace '^agentspace: ', '')))
      & $wipe } } -Setup {
    & $seed
    & $writeTemporary ([DateTime]::UtcNow.AddHours(-1))
  }
}
Exit-ConformanceRun
