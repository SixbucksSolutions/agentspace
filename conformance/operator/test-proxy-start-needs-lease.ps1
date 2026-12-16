#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of E1.08-T01-S01 (#0468; D171 G1, G2 and G9, D172 K1 to K5): a connection through the
# ProxyCommand starts a stopped host only for a live lease (docs/operator.md, "Starting a host and waiting for it",
# "The ProxyCommand", "From the ProxyCommand", "What a caller sees", "What the laptop sends", "Environment
# variables"; docs/conformance.md, "v1.08-T01-S01's cases and plants"). It is run through the test seam, in a
# throwaway home, with the stand-ins of host-commands-common.ps1 for `aws`, `ssh` and `scp`.
#
# What it does: each case seeds the host registry, one instance's state and the lease state file, runs the
# ProxyCommand once with AGENTSPACE_NESTED unset, unless the case says otherwise, and judges what the stand-in `aws`
# logged (the kinds of its calls, never their output), the exit code, stdout, stderr and the lease state file. A
# case whose stand-in `aws` was never called, or never read the instance's state, FAILS and says so: it MUST NOT
# pass for lack of a call.
#
# Cases, with every plant each one fails under, `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, or
# `(no plant: <why>)`:
#   1. A stopped host through its host alias with no live lease is not started: no lease state file, and a file
#      holding only a released and an expired lease. Exit 1, nothing on stdout, exactly the one line of K4, no
#      `ec2 start-instances`, no `ec2 wait`, no Session Manager call and no tunnel (sl1).
#   2. The same with the host `stopping`: refused before the wait, so no `ec2 wait` is called (sl1, sl8).
#   3. A lease live when the connection begins and released while `ec2 wait instance-stopped` runs: the stand-in
#      `aws` replaces the lease state file with a released copy during the wait. Nothing is started, and the
#      line is the last on stderr, through the host alias and through the lease's own alias (sl1, sl2).
#   4. A `pending` lease of the host counts: the host is started and the tunnel opened (sl3).
#   5. A lease state file that is not valid starts nothing: the line of the lease records that could not be
#      read, naming the host alias, exact; with AGENTSPACE_DIAGNOSTIC set it is still the last line (sl4).
#   6. AGENTSPACE_NO_START set and not empty starts nothing, with a live lease and with AGENTSPACE_NESTED set
#      beside it, for a stopped and a stopping host; a running host is still reached; set and empty it is not set,
#      and any other value than `1`, `yes` here, is set (sl11; beside AGENTSPACE_NESTED sl5 too, and for the stopping
#      host sl8 too).
#   7. The ProxyCommand's token push starts its ssh with AGENTSPACE_NO_START=1, and a person's `up` push does not.
#      The stand-in `ssh` records only whether the variable is `1`, never any other value (sl6).
#   8. AGENTSPACE_NESTED set: the host is started with no lease state file, as a nested sync's connection needs (sl7).
#   9. A live lease of the project on another platform alone (sl1, sl9), and of another project alone (sl1,
#      sl10), start nothing.
#  10. Controls: a running host through its host alias is reached with no lease, and with a lease state file that
#      is not valid; a live `ready` lease starts a stopped host through the host alias and through its own alias.
#
# The plants are one edit under crates\ each, conformance\operator\plants\patches\sl1.patch to sl11.patch, made by
# make-plants.ps1 there; their table, with the results each one fails, is in docs/conformance.md, "v1.08-T01-S01's
# cases and plants". A result is tagged with every plant that makes it fail and with no other, and
# `scripts\plant-verdict.ps1` refuses a plant that a result tagged with it passes.
#   sl1-no-lease        No live lease still allows the start.
#   sl2-after-wait      before_start is not asked after the wait for `stopped` (#0467).
#   sl3-pending         Only a `ready` lease counts as live.
#   sl4-unreadable      A lease state file that cannot be read allows the start.
#   sl5-no-start-nested AGENTSPACE_NESTED is looked at before AGENTSPACE_NO_START.
#   sl6-push            The push's ssh does not carry AGENTSPACE_NO_START.
#   sl7-nested          AGENTSPACE_NESTED does not skip the lease read.
#   sl8-wait-first      before_wait is not asked, so a refusal waits first.
#   sl9-platform        A live lease of the project on another platform counts.
#   sl10-project        A live lease of another project on the platform counts.
#   sl11-no-start       AGENTSPACE_NO_START is ignored entirely.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every instance ID and lease ID is made up, every write and delete calls Assert-ConformancePath at
# the call, and a failure reason names what differs from the spec and never quotes a program's output. The stand-in
# `ssh` records whether AGENTSPACE_NO_START is `1`, and no other value of it.
#
# The programs under test are the ones AGENTSPACE_SSH_PROXY_CMD and AGENTSPACE_OPERATOR_CMD name; unset, each
# takes its default from conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-proxy-start-needs-lease.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (Exit-ConformanceRun,
# the file's last line, so that a failure reaches the lane).
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')
. (Join-Path $PSScriptRoot 'platform-common.ps1')

$ErrorActionPreference = 'Stop'

# ---- The spec's texts, copied from docs/operator.md and never from a run ----
$script:SlNoLive = 'agentspace: No lease is live for this host; it was not started, and no connection was opened. Create a new lease.'
$script:SlNoStart = 'agentspace: The host is not running, and this connection may not start it; no connection was opened.'
$script:SlHostAlias = 'agentspace-host.agentspace'
$script:SlUnreadable = "agentspace: The lease records could not be read; no connection was opened for $($script:SlHostAlias). Run 'agentspace lease list' to see the error."
# A made-up lease of the project, and the alias it has (agentspace-<project>-<first 8 hex digits of its ID>).
$script:SlLeaseId = 'abc10001-0000-4000-8000-000000000001'
$script:SlLeaseAlias = 'agentspace-agentspace-abc10001'
$script:SlZone = 'America/New_York'

# ---- Judging a run ----

# The problems of one run, from the facts a case gathered: a hashtable of Exit, TimedOut, Stdout, Stderr, Kinds (the
# first two arguments of each call the stand-in aws logged, in order), SshCount, ScpCount, ScpOrSshAllowed and the
# lease state file as the case left it (LeasesNow) and as it MUST be (LeasesWant), each a Base64 text or '' for none.
# $Want holds Mode (Refused, Started or Reached), Line, Exact, Waits, MinLines, Diagnostic and PushAllowed.
#   Refused  Exit 1, nothing on stdout, no start, as many waits as $Want.Waits (default none), no Session Manager
#            call, at least one read of the instance's state, and $Want.Line the last line of stderr (all of it,
#            when Exact).
#   Started  Exit 0, nothing on stdout, one `ec2 start-instances` and one tunnel.
#   Reached  Exit 0, nothing on stdout, no start, no wait and one tunnel.
# Every mode: the stand-in aws was called, no runtime error record on stderr, the lease state file as it MUST be,
# and no ssh or scp unless the case allows it (a push).
function Get-SlProblems {
  param([Parameter(Mandatory)][hashtable]$Facts, [Parameter(Mandatory)][hashtable]$Want)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Facts.TimedOut) { $p.Add('It timed out'); return $p.ToArray() }
  $kinds = @($Facts.Kinds)
  $count = { param([string]$K) @($kinds | Where-Object { $_ -ceq $K }).Count }
  $starts = & $count 'ec2 start-instances'
  $waits = & $count 'ec2 wait'
  $tunnels = & $count 'ssm start-session'
  $reads = & $count 'ec2 describe-instances'
  $ssm = @($kinds | Where-Object { $_ -clike 'ssm *' }).Count
  if ($kinds.Count -eq 0) { $p.Add('The stand-in aws was never called, so the case shows nothing'); return $p.ToArray() }
  if ($reads -eq 0) { $p.Add('The instance''s state was never read, so the case shows nothing') }
  $wantExit = if ($Want.Mode -ceq 'Refused') { 1 } else { 0 }
  if ($Facts.Exit -ne $wantExit) { $p.Add("Exit $($Facts.Exit), not $wantExit") }
  if ($Facts.Stdout.Length -gt 0) { $p.Add('Stdout is not empty') }
  # A diagnostic line names a problem in the backend's own words, so the scan for an error record skips a case that asks for it.
  if (-not $Want.Diagnostic -and $Facts.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $p.Add('Stderr shows a runtime error record') }
  switch ($Want.Mode) {
    'Refused' {
      if ($starts -ne 0) { $p.Add("The host was asked to start $starts times, not 0") }
      $wantWaits = if ($Want.ContainsKey('Waits')) { [int]$Want.Waits } else { 0 }
      if ($waits -ne $wantWaits) { $p.Add("The wait for the host to stop was run $waits times, not $wantWaits") }
      if ($ssm -ne 0) { $p.Add("$ssm Session Manager calls were made after a refusal, not 0") }
      $lines = @($Facts.Stderr -split "`r?`n" | Where-Object { $_.Trim() -ne '' })
      if ($lines.Count -eq 0 -or $lines[-1].Trim() -cne $Want.Line) { $p.Add('The last line on stderr is not the refusal''s line') }
      if ($Want.Exact -and $Facts.Stderr -cne ($Want.Line + "`n")) { $p.Add('Stderr is not exactly the refusal''s line') }
      if ($Want.ContainsKey('MinLines') -and $lines.Count -lt [int]$Want.MinLines) { $p.Add("Stderr holds $($lines.Count) lines, fewer than the $($Want.MinLines) the refusal and its diagnostic make") }
    }
    'Started' {
      if ($starts -ne 1) { $p.Add("The host was asked to start $starts times, not once") }
      if ($tunnels -ne 1) { $p.Add("The tunnel was started $tunnels times, not once") }
    }
    'Reached' {
      if ($starts -ne 0) { $p.Add("The host was asked to start $starts times, not 0") }
      if ($waits -ne 0) { $p.Add("The wait for the host to stop was run $waits times, not 0") }
      if ($tunnels -ne 1) { $p.Add("The tunnel was started $tunnels times, not once") }
    }
    default { $p.Add("The case names a mode, '$($Want.Mode)', that the check does not know") }
  }
  if (-not $Want.PushAllowed -and ($Facts.SshCount -gt 0 -or $Facts.ScpCount -gt 0)) { $p.Add('ssh or scp was started') }
  if ($Facts.LeasesNow -cne $Facts.LeasesWant) { $p.Add('The lease state file is not as the case left it, or as the stand-in aws was to leave it') }
  $p.ToArray()
}

# ---- The fixture's state ----

function Get-SlLeasesPath { Join-Path $script:Fx.H.StateDir 'leases.json' }
function Get-SlSwapPath { Join-Path $script:Fx.Standins 'swap-leases.json' }
function Get-SlBase64([string]$Path) {
  $b = Get-FileBytesOrNull $Path
  if ($null -eq $b) { return '' }
  [Convert]::ToBase64String([byte[]]$b)
}

# Puts the case at its start: the host registry and the instance's state (the box's record and agentspace's, whose
# instance is $State), and no lease state file and no swap file. $Extra is more scenario, such as a step of
# `ec2 wait` that replaces the lease state file.
function Reset-SlCase([Parameter(Mandatory)][string]$State, [hashtable]$Extra = @{}) {
  $fx = $script:Fx
  Reset-HostCase
  Remove-HomePath (Get-SlLeasesPath)
  Remove-HomePath (Get-SlSwapPath)
  Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -InstanceId $script:IdA))
  Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:IdA -State $State) (Get-HealthyAnswers -Id $script:IdBox) $Extra)
}
# Writes a lease state file, as the lease CLI does, into $Path. The records MUST validate against the schema, or
# this throws, since a bad record is the check's mistake.
function Write-SlLeases([Parameter(Mandatory)][string]$Path, [string[]]$Record = @()) {
  $fx = $script:Fx
  $text = '{"version":0,"leases":[' + ($Record -join ',') + ']}' + "`n"
  if (-not (Test-ConformanceSchema -Json $text -Schema 'state/leases.state.schema.json')) { throw 'The seeded lease state file does not validate against its schema.' }
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $fx.H -Path (Split-Path -Parent $Path)) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $fx.H -Path $Path), [Text.UTF8Encoding]::new($false).GetBytes($text))
}
# Writes text to the lease state file as it is, for a file that is not valid.
function Write-SlLeasesText([string]$Text) {
  $fx = $script:Fx
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.H.StateDir) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $fx.H -Path (Get-SlLeasesPath)), [Text.UTF8Encoding]::new($false).GetBytes($Text))
}
# A live `ready` lease of the project on a platform, and its alias.
function New-SlLive([string]$Project = 'agentspace', [string]$Platform = 'linux/arm64', [string]$Id = $script:SlLeaseId) {
  New-PfLease -Project $Project -State ready -Platform $Platform -Expires (Get-PfAhead 30) -Id $Id
}
function New-SlReleased([string]$Id = $script:SlLeaseId) {
  New-PfLease -Project 'agentspace' -State released -Expires (Get-PfAhead 30) -Released (Get-PfAgo 1) -Id $Id
}

# The step of the stand-in aws that answers `ec2 wait`, and in doing so replaces the lease state file with the
# swap file (the released copy of the lease): the stand-in makes the replacement before it exits, so the
# ProxyCommand reads the file only after it is whole.
function New-SlSwapStep {
  $s = New-Step
  $s.moveFrom = Get-SlSwapPath
  $s.moveTo = Get-SlLeasesPath
  $s
}

# Runs the ProxyCommand once and judges it. $Setup runs after Reset-SlCase's own work is asked for by the case
# itself. $Want is Get-SlProblems's. $Extra, when given, is a scriptblock that returns more problems, which the
# case needs for what only it can see.
function Test-SlCase {
  param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string[]]$Arguments,
    [Parameter(Mandatory)][hashtable]$Want,
    [Parameter(Mandatory)][scriptblock]$Setup,
    [hashtable]$Environment = @{},
    [scriptblock]$Extra = $null
  )
  $fx = $script:Fx
  try {
    if (-not $fx.Proxy) { Write-ConformanceResult -Name $Name -Status FAIL -Reason 'Neither AGENTSPACE_SSH_PROXY_CMD nor its default names a program'; return }
    & $Setup
    $before = Get-SlBase64 (Get-SlLeasesPath)
    $swap = Get-SlBase64 (Get-SlSwapPath)
    $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD' -ConformanceHome $fx.H -Arguments $Arguments -Environment ($fx.Env + $Environment) -TimeoutSeconds 120
    $facts = @{
      Exit = $r.ExitCode; TimedOut = [bool]$r.TimedOut; Stdout = [string]$r.Stdout; Stderr = [string]$r.Stderr
      Kinds = @(Get-AwsCalls | ForEach-Object { $_.a[0] + ' ' + $_.a[1] })
      SshCount = @(Get-SshCalls).Count; ScpCount = @(Get-ScpCalls).Count
      LeasesNow = (Get-SlBase64 (Get-SlLeasesPath))
      LeasesWant = $(if ($swap) { $swap } else { $before })
    }
    $p = [System.Collections.Generic.List[string]]::new()
    foreach ($m in @(Get-SlProblems -Facts $facts -Want $Want)) { if ($m) { $p.Add([string]$m) } }
    if ($Extra) { foreach ($m in @(& $Extra $r)) { if ($m) { $p.Add([string]$m) } } }
    if ($p.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
    else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($p -join '; ')) }
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  }
}

# ============ Without a receipt: nothing is pushed, so the cases judge what is started ============
Invoke-HostFile -FileName 'test-proxy-start-needs-lease.ps1' -Body {
  param($fx)
  $fx | Add-Member -NotePropertyName Proxy -NotePropertyValue (Get-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD') -Force
  $host1 = @($script:SlHostAlias)
  $leaseAlias = @($script:SlLeaseAlias)
  $pn = 'operator.md#the-proxycommand'
  $fh = 'operator.md#from-the-proxycommand'
  $sw = 'operator.md#starting-a-host-and-waiting-for-it'
  $ev = 'operator.md#environment-variables'
  $noLive = $script:SlNoLive
  $noStart = $script:SlNoStart
  $refuseExact = @{ Mode = 'Refused'; Line = $noLive; Exact = $true }

  # ---- 1. A stopped host and no live lease ----
  Test-SlCase -Name "${pn}: A stopped host reached by its host alias with no lease state file is not started: exit 1, the one line, no start, no wait, no tunnel (plant sl1-no-lease)" -Arguments $host1 -Want $refuseExact -Setup {
    Reset-SlCase 'stopped'
  }
  Test-SlCase -Name "${pn}: A stopped host reached by its host alias with only a released and an expired lease is not started (plant sl1-no-lease)" -Arguments $host1 -Want $refuseExact -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @((New-SlReleased), (New-PfLease -Project 'agentspace' -State ready -Expires (Get-PfAgo 5) -Id 'abc10002-0000-4000-8000-000000000002'))
  }

  # ---- 2. The same host stopping: no wait first ----
  Test-SlCase -Name "${sw}: A stopping host with no live lease is refused before the wait for it to stop, so no ec2 wait is run (plants sl1-no-lease, sl8-wait-first)" -Arguments $host1 -Want $refuseExact -Setup {
    Reset-SlCase 'stopping'
  }

  # ---- 3. A lease released during the wait ----
  $swapWant = @{ Mode = 'Refused'; Line = $noLive; Exact = $false; Waits = 1 }
  Test-SlCase -Name "${sw}: A lease released while the wait for a stopping host runs, reached by its host alias, starts nothing, and the refusal's line is the last on stderr (plants sl1-no-lease, sl2-after-wait)" -Arguments $host1 -Want $swapWant -Setup {
    Reset-SlCase 'stopping' @{ 'ec2 wait' = @(New-SlSwapStep) }
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
    Write-SlLeases (Get-SlSwapPath) @(New-SlReleased)
  }
  Test-SlCase -Name "${sw}: A lease released while the wait for a stopping host runs, reached by the lease's own alias, starts nothing, and the refusal's line is the last on stderr (plants sl1-no-lease, sl2-after-wait)" -Arguments $leaseAlias -Want $swapWant -Setup {
    Reset-SlCase 'stopping' @{ 'ec2 wait' = @(New-SlSwapStep) }
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
    Write-SlLeases (Get-SlSwapPath) @(New-SlReleased)
  }

  # ---- 4. A pending lease counts ----
  Test-SlCase -Name "${pn}: A pending lease of the host is live, so a stopped host reached by its host alias is started and the tunnel opened (plant sl3-pending)" -Arguments $host1 -Want @{ Mode = 'Started' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-PfLease -Project 'agentspace' -State pending -Id $script:SlLeaseId)
  }

  # ---- 5. A lease state file that is not valid ----
  Test-SlCase -Name "${fh}: A lease state file that is not valid starts nothing, through the host alias: the line of the lease records that could not be read, naming the alias, exact (plant sl4-unreadable)" -Arguments $host1 -Want @{ Mode = 'Refused'; Line = $script:SlUnreadable; Exact = $true } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeasesText '{ this is not a lease state file'
  }
  Test-SlCase -Name "${fh}: With AGENTSPACE_DIAGNOSTIC set, a lease state file that is not valid still starts nothing, and the refusal's line is the last, after the line naming the file (plant sl4-unreadable)" -Arguments $host1 -Want @{ Mode = 'Refused'; Line = $script:SlUnreadable; Exact = $false; MinLines = 2; Diagnostic = $true } -Environment @{ AGENTSPACE_DIAGNOSTIC = '1' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeasesText '{ this is not a lease state file'
  }

  # ---- 6. AGENTSPACE_NO_START ----
  Test-SlCase -Name "${ev}: AGENTSPACE_NO_START set with AGENTSPACE_NESTED and a live lease starts nothing: the NO_START line, exact (plants sl5-no-start-nested, sl11-no-start)" -Arguments $host1 -Want @{ Mode = 'Refused'; Line = $noStart; Exact = $true } -Environment @{ AGENTSPACE_NO_START = '1'; AGENTSPACE_NESTED = '1' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
  }
  Test-SlCase -Name "${ev}: AGENTSPACE_NO_START set starts nothing for a live lease, whatever else is set: the NO_START line, exact (plant sl11-no-start)" -Arguments $host1 -Want @{ Mode = 'Refused'; Line = $noStart; Exact = $true } -Environment @{ AGENTSPACE_NO_START = '1' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
  }
  Test-SlCase -Name "${ev}: AGENTSPACE_NO_START set to a value that is not 1 is set all the same, and starts nothing (plant sl11-no-start)" -Arguments $host1 -Want @{ Mode = 'Refused'; Line = $noStart; Exact = $true } -Environment @{ AGENTSPACE_NO_START = 'yes' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
  }
  Test-SlCase -Name "${sw}: AGENTSPACE_NO_START set refuses a stopping host before the wait, with a live lease, so no ec2 wait is run (plants sl8-wait-first, sl11-no-start)" -Arguments $host1 -Want @{ Mode = 'Refused'; Line = $noStart; Exact = $true } -Environment @{ AGENTSPACE_NO_START = '1' } -Setup {
    Reset-SlCase 'stopping'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
  }
  Test-SlCase -Name "${ev}: AGENTSPACE_NO_START set does not keep a running host from being reached, which is what the keeper's read of it needs (no plant: a control, which every plant leaves passing)" -Arguments $host1 -Want @{ Mode = 'Reached' } -Environment @{ AGENTSPACE_NO_START = '1' } -Setup {
    Reset-SlCase 'running'
  }
  Test-SlCase -Name "${ev}: AGENTSPACE_NO_START set and empty is not set: a stopped host with a live lease is started (no plant: a control, which every plant leaves passing)" -Arguments $host1 -Want @{ Mode = 'Started' } -Environment @{ AGENTSPACE_NO_START = '' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
  }

  # ---- 8. A nested connection ----
  Test-SlCase -Name "${fh}: With AGENTSPACE_NESTED set the lease state file is not read: a stopped host is started with no lease state file, as a nested sync's connection needs (plant sl7-nested)" -Arguments $host1 -Want @{ Mode = 'Started' } -Environment @{ AGENTSPACE_NESTED = '1' } -Setup {
    Reset-SlCase 'stopped'
  }

  # ---- 9. A live lease that is not the host's ----
  Test-SlCase -Name "${fh}: A live lease of the project on another platform does not count: a stopped host is not started (plants sl1-no-lease, sl9-platform)" -Arguments $host1 -Want $refuseExact -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive -Platform 'linux/amd64')
  }
  Test-SlCase -Name "${fh}: A live lease of another project on the platform does not count: a stopped host is not started (plants sl1-no-lease, sl10-project)" -Arguments $host1 -Want $refuseExact -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive -Project 'bravo')
  }

  # ---- 10. Controls ----
  Test-SlCase -Name "${pn}: A running host reached by its host alias with no lease is reached as it always was: one tunnel, no start, no wait (no plant: a control, which every plant leaves passing)" -Arguments $host1 -Want @{ Mode = 'Reached' } -Setup {
    Reset-SlCase 'running'
  }
  Test-SlCase -Name "${fh}: A running host reached by its host alias is reached whatever the lease state file holds, even a file that is not valid, since the gate reads no lease for it (no plant: a control, which every plant leaves passing)" -Arguments $host1 -Want @{ Mode = 'Reached' } -Setup {
    Reset-SlCase 'running'
    Write-SlLeasesText '{ this is not a lease state file'
  }
  Test-SlCase -Name "${pn}: A live ready lease starts a stopped host reached by its host alias: one start, one tunnel, exit 0 (no plant: a control, which every plant leaves passing)" -Arguments $host1 -Want @{ Mode = 'Started' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
  }
  Test-SlCase -Name "${pn}: A live ready lease starts a stopped host reached by the lease's own alias: one start, one tunnel, exit 0 (no plant: a control, which every plant leaves passing)" -Arguments $leaseAlias -Want @{ Mode = 'Started' } -Setup {
    Reset-SlCase 'stopped'
    Write-SlLeases (Get-SlLeasesPath) @(New-SlLive)
  }
}

# ============ With a receipt: the token push's ssh ============
Invoke-HostFile -FileName 'test-proxy-start-needs-lease.ps1' -Push -Body {
  param($fx)
  $fx | Add-Member -NotePropertyName Proxy -NotePropertyValue (Get-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD') -Force
  $send = 'operator.md#what-the-laptop-sends'
  $zoneEnv = @{ AGENTSPACE_TIMEZONE = $script:SlZone }
  # The pushes the stand-in ssh logged: each is a call with BatchMode=yes among its arguments, and carries
  # whether AGENTSPACE_NO_START was `1` when it started, and nothing more of the variable.
  function Get-SlPushes { @(Get-SshCalls | Where-Object { @($_.a) -ccontains 'BatchMode=yes' }) }

  Test-SlCase -Name "${send}: The ssh of the ProxyCommand's token push carries AGENTSPACE_NO_START=1, so that a release during the push cannot start the host again (plant sl6-push)" -Arguments @($script:SlHostAlias) -Want @{ Mode = 'Reached'; PushAllowed = $true } -Environment $zoneEnv -Setup {
    Reset-SlCase 'running'
  } -Extra {
    param($Run)
    $c = @(Get-SlPushes)
    if ($c.Count -ne 1) { "The push's ssh was started $($c.Count) times, not once, so the case shows nothing" }
    elseif ($c[0].noStart -ne $true) { 'The ssh of the push did not carry AGENTSPACE_NO_START=1' }
  }

  # A person's up pushes with no such variable: it starts the host on its own word, and its nested connection
  # is allowed by AGENTSPACE_NESTED.
  $name = "${send}: The ssh of a person's up push does not carry AGENTSPACE_NO_START (no plant: a control, which every plant leaves passing)"
  try {
    Reset-SlCase 'running'
    $r = Invoke-HostRun -Arguments @('up', '-Host', 'agentspace') -Environment $zoneEnv
    $p = [System.Collections.Generic.List[string]]::new()
    if ($r.TimedOut) { $p.Add('It timed out') }
    elseif ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
    $c = @(Get-SlPushes)
    if ($c.Count -ne 1) { $p.Add("The push's ssh was started $($c.Count) times, not once, so the case shows nothing") }
    elseif ($c[0].noStart -ne $false) { $p.Add('The ssh of the push did not record that AGENTSPACE_NO_START was not 1') }
    if ($p.Count -eq 0) { Write-ConformanceResult -Name $name -Status PASS }
    else { Write-ConformanceResult -Name $name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($p -join '; ')) }
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name $name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  }
}
Exit-ConformanceRun
