#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of `status`, `status -Host` and `status -All` over a host whose instance is going
# away (docs/operator.md, "status", "status -All", "Calls by command"; card #0295, E1.0-T02-S03, which
# answers #0278; the dev lead's pin T02-S03-P1).
#
# THE GAP. While a host's instance is `shutting-down` or `terminated`, its root volume is already
# detached, so `ec2 describe-instances` answers it with no `BlockDeviceMappings` element at its
# `RootDeviceName`, or one with no `Ebs.VolumeId` (an empty `BlockDeviceMappings` array included). Before
# the pin, `status -All` failed that host's part with "Unexpected answer from ec2 describe-instances: no
# Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId." and exited 1, though the other
# hosts read.
#
# THE PIN (T02-S03-P1). For an instance in the state `shutting-down` or `terminated` with no root volume
# ID, the report is the same five lines with `Disk      -` (the label padded to 10 characters, then one
# `-`), no failure line and no volume call for it, and `SSM       -`; `Instance`, `State` and `Type`
# print as for any instance. That holds for `status`, `status -Host` and `status -All`. Under `-All` that
# host's `Leases` (and, where it applies, `Guard`) lines follow as for any host, and the host does not
# count as failed. D269 P4 adds a stopped host with an empty root slot. It needs a matching snapshot.
# A root mapping without a volume ID is still malformed on a stopped host.
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh` and `scp` that
# log every call and answer from files beside them (conformance/operator/host-commands-common.ps1), over
# a host registry the case writes and a lease state file the case seeds in the home's state folder. Each
# case compares stderr line by line, stdout (empty), the exit code, and the AWS CLI calls, in order and
# exactly: the call list is never skipped.
#
# Cases:
#   -All terminated    A registry of three hosts, swimcoach's and a host whose instance is `terminated` with an
#                      empty BlockDeviceMappings, then a normal host: exit 0, the going-away host's part
#                      is exactly its Host line, its five lines (`State     terminated`, `Disk      -`,
#                      `SSM       -`) and its Leases line, the other parts are as for any running host, and
#                      no line says a host failed.
#   -All shutting-down The same for `shutting-down` and a mapping at the root device whose Ebs has no
#                      VolumeId.
#   -All other device  The same for `terminated` and a mapping at another device name only, so none is
#                      at the root device name.
#   -All with a Guard  A going-away host is never given a Guard line: it is not running.
#   status -Host       The five lines of a `terminated` host, exit 0.
#   status             The five lines of a `terminated` host, exit 0.
#   Calls              For the going-away host, one `ec2 describe-instances` and no other call that names its
#                      instance or its volume; the whole call list exactly, with the run's exit 0.
#   Controls           A `running` instance with an empty BlockDeviceMappings still fails its part with the
#                      message above, and `-All` goes on and exits 1 with `1 of 3 hosts failed.`; the same
#                      for `pending`, `stopping`, a malformed stopped root and for `status -Host`.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. The operator is given the stand-in `aws`, `ssh`
# and `scp` by AGENTSPACE_AWS_CMD, AGENTSPACE_SSH_CMD and AGENTSPACE_SCP_CMD, and each case compares the
# calls that reached the stand-in with the calls the spec gives, so a call that reached any other
# program would show as a missing one. Every instance and volume ID and every lease ID is made up, and a
# failure reason never quotes the program's output. Every write and delete goes through
# Assert-ConformancePath at the call.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-status-going-away.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'
$script:LeaseSeq = 0

# ---- The answers ----

# An `ec2 describe-instances` answer, as the AWS CLI prints it, whose BlockDeviceMappings are given.
function New-DescribeDoc {
  param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$State, [AllowEmptyCollection()][object[]]$Mappings = @(), [string]$Type = 'm9g.xlarge', [string]$Root = '/dev/sda1')
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ Reservations = @([ordered]@{ Instances = @([ordered]@{
          InstanceId = $Id; State = [ordered]@{ Name = $State }; LaunchTime = '2020-01-01T00:00:00+00:00'; InstanceType = $Type; RootDeviceName = $Root
          BlockDeviceMappings = @($Mappings)
        }) }) })
}
# A mapping at a device name, with an Ebs that holds no VolumeId.
function New-NoVolumeMapping([string]$Device = '/dev/sda1') {
  [ordered]@{ DeviceName = $Device; Ebs = [ordered]@{ DeleteOnTermination = $true; Status = 'detached' } }
}
# A mapping at a device name, with an Ebs that holds a volume, for the device that is not the root.
function New-VolumeMapping([string]$Device, [string]$Id) {
  [ordered]@{ DeviceName = $Device; Ebs = [ordered]@{ VolumeId = (Get-VolumeOf $Id); DeleteOnTermination = $false; Status = 'attached' } }
}

# ---- The lease state file: one pending lease for each project given, so that each host counts 1 live ----
function New-PendingLease([string]$Project) {
  $script:LeaseSeq++
  $n = '{0:x8}' -f $script:LeaseSeq
  [ordered]@{ id = "$n-0000-4000-8000-00000000cafe"; project = $Project; state = 'pending'; platform = 'linux/arm64'; profile = 'agent-linux'; size = 'm'; ttl_seconds = 28800; created_at = '2026-11-01T00:00:00Z'; driver = 'ec2' }
}
function Set-PendingLeases([string[]]$Projects) {
  $text = ([ordered]@{ version = 0; leases = @($Projects | ForEach-Object { New-PendingLease $_ }) } | ConvertTo-Json -Compress -Depth 10) + "`n"
  if (-not (Test-ConformanceSchema -Json $text -Schema 'state/leases.state.schema.json')) { throw 'The case seeded a lease state file that the state schema refuses.' }
  New-HomeFolder $script:Fx.H.StateDir
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path (Join-Path $script:Fx.H.StateDir 'leases.json')), [Text.UTF8Encoding]::new($false).GetBytes($text))
}

# ---- The lines a report is expected to hold ----
function Get-HostLineOf([string]$Project) {
  $stack = "agentspace-host-$Project"
  "Host      $Project ($stack), ready"
}
# A running host's five lines and its Leases line, as for any host a live lease explains.
function Get-RunningPart([string]$Project, [string]$Id) {
  $o = [System.Collections.Generic.List[string]]::new()
  $o.Add((Get-HostLineOf $Project))
  foreach ($l in ((Get-StatusLines $Id 'running' 'm9g.xlarge' 20 'online') -split "`n")) { if ($l -ne '') { $o.Add($l) } }
  $o.Add('Leases    1 live')
  , $o.ToArray()
}
# The five lines of an instance going away: no volume, so `Disk      -`, and no Session Manager read.
function Get-GoingAwayFive([string]$Id, [string]$State) {
  @("Instance  $Id", "State     $State", 'Type      m9g.xlarge', 'Disk      -', 'SSM       -')
}
function Get-GoingAwayPart([string]$Project, [string]$Id, [string]$State) {
  , (@(Get-HostLineOf $Project) + (Get-GoingAwayFive $Id $State) + @('Leases    1 live'))
}
function Join-Parts([object[]]$Parts) { $all = [System.Collections.Generic.List[string]]::new(); foreach ($p in $Parts) { foreach ($l in $p) { $all.Add([string]$l) } }; , $all.ToArray() }

$script:Unexpected = 'agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId.'

Invoke-HostFile -FileName 'test-unmet-status-going-away.ps1' -Body {
  param($fx)
  $idBox = $script:IdBox
  $iGone = 'i-5a5a5a5a5a5a5a5a5'
  $iNext = 'i-6b6b6b6b6b6b6b6b6'
  $secS = 'operator.md#status--all'
  $secP = 'operator.md#status'
  $secC = 'operator.md#calls-by-command'

  $snapshotCall = 'ec2 describe-snapshots --region us-east-2 --output json --owner-ids self --filters Name=tag-key,Values=agentspace-boot'
  $snapshot = @{
    SnapshotId = 'snap-' + ('a' * 17); State = 'completed'; Encrypted = $true
    VolumeId = (Get-VolumeOf $iGone); VolumeSize = 12; FullSnapshotSizeInBytes = 9126805504
    StartTime = '2020-01-02T00:00:00Z'
    Tags = @(
      @{ Key = 'agentspace-boot'; Value = 'agentspace' }
      @{ Key = 'agentspace-boot-machine'; Value = $iGone }
      @{ Key = 'agentspace-boot-launch'; Value = '2020-01-01T00:00:00+00:00' })
  }
  $saved = ConvertTo-Json -Depth 8 -Compress -InputObject @{ Snapshots = @($snapshot) }
  $since = ([DateTimeOffset]::FromUnixTimeSeconds(1577923200)).ToLocalTime().ToString('h:mmtt \o\n yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture).ToLowerInvariant()
  # Three hosts in the registry's order: swimcoach's, the host whose instance is going away, a normal host.
  $setHosts = {
    param([string]$GoneState, $GoneMappings)
    Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'ready' -InstanceId $iGone), (New-HostRecord -Project 'zeta' -State 'ready' -InstanceId $iNext))
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $idBox) @{ 'ec2 describe-snapshots' = @(New-Step $saved); "ec2 describe-instances $iGone" = @(New-Step (New-DescribeDoc -Id $iGone -State $GoneState -Mappings $GoneMappings)) } (Get-HealthyAnswers -Id $iNext))
    Set-PendingLeases @('swimcoach', 'agentspace', 'zeta')
  }
  # The calls of a run over those three hosts, one region: the going-away host is named by the one
  # describe-instances alone.
  $callsAll = @((Get-CallDescribeAll @($idBox, $iGone, $iNext)), (Get-CallVolumesAll @($idBox, $iNext)), (Get-CallSsmAll @($idBox, $iNext)))

  # ============ status -All: the host whose instance is going away is reported, and no host fails ============
  $goingAway = @(
    @{ Label = 'terminated, with an empty BlockDeviceMappings'; State = 'terminated'; Mappings = @() },
    @{ Label = 'shutting-down, with a mapping at the root device whose Ebs has no VolumeId'; State = 'shutting-down'; Mappings = @((New-NoVolumeMapping '/dev/sda1')) },
    @{ Label = 'terminated, with a mapping at another device name only, so none is at the root device name'; State = 'terminated'; Mappings = @((New-VolumeMapping '/dev/sdb' $iGone)) }
  )
  foreach ($g in $goingAway) {
    $state = $g.State; $mappings = $g.Mappings
    Test-HostCase "${secS}: a host whose instance is $($g.Label) is reported by its Host line, its five lines with State $state, Disk - and SSM -, and its Leases line, and no host fails: the other hosts are reported as usual, no line says a host failed, exit 0" @('status', '-All') @{
      Exit = 0; Calls = $callsAll
      Stderr = (Join-Lines (Join-Parts @((Get-RunningPart 'swimcoach' $idBox), (Get-GoingAwayPart 'agentspace' $iGone $state), (Get-RunningPart 'zeta' $iNext))))
      Check = { param($run, $started)
        if ($run.Stderr -cmatch 'hosts failed') { 'A line says a host failed' }
        if ($run.Stderr -cmatch 'Unexpected answer') { 'A line holds a failure about the answer' }
        if ($run.Stderr -cmatch '(?m)^Guard ') { 'A Guard line was printed, though no host is running without a live lease' }
      } } -Setup { & $setHosts $state $mappings }
  }

  # ============ status -All: the same host with no live lease gets no Guard line, since it is not running ============
  Test-HostCase "${secS}: a going-away host no live lease explains has no Guard line, since only a running host gets one: its part ends with Leases    0 live, and no host fails, exit 0" @('status', '-All') @{
    Exit = 0; Calls = $callsAll
    Stderr = (Join-Lines (Join-Parts @((Get-RunningPart 'swimcoach' $idBox), (@(Get-HostLineOf 'agentspace') + (Get-GoingAwayFive $iGone 'terminated') + @('Leases    0 live')), (Get-RunningPart 'zeta' $iNext)))) } -Setup {
    & $setHosts 'terminated' @()
    Set-PendingLeases @('swimcoach', 'zeta')
  }

  # ============ status -Host and status ============
  Test-HostCase "${secP}: status -Host <project> prints the five lines of a terminated host with an empty BlockDeviceMappings, with Disk - and SSM -, and exit 0, after one ec2 describe-instances and no other AWS call" @('status', '-Host', 'agentspace') @{
    Exit = 0; Calls = @((Get-CallDescribe $iGone))
    Stderr = (Join-Lines (Get-GoingAwayFive $iGone 'terminated')) } -Setup {
    Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'ready' -InstanceId $iGone))
    Set-AwsScenario @{ "ec2 describe-instances $iGone" = @(New-Step (New-DescribeDoc -Id $iGone -State 'terminated' -Mappings @())) }
  }
  Test-HostCase "${secP}: status prints the five lines of a shutting-down host whose mapping at the root device has no VolumeId, with Disk - and SSM -, and exit 0, after one ec2 describe-instances and no other AWS call" @('status', '-Host', 'swimcoach') @{
    Exit = 0; Calls = @((Get-CallDescribe $idBox))
    Stderr = (Join-Lines (Get-GoingAwayFive $idBox 'shutting-down')) } -Setup {
    Set-HostsRecords @((New-BoxRecord))
    Set-AwsScenario @{ "ec2 describe-instances $idBox" = @(New-Step (New-DescribeDoc -Id $idBox -State 'shutting-down' -Mappings @((New-NoVolumeMapping '/dev/sda1')))) }
  }

  # ============ The calls made for a host whose instance is going away ============
  Test-HostCase "${secC}: for a host whose instance is terminated with no root volume, status -All names it in one ec2 describe-instances and in no other call, neither its instance nor its volume, no describe-volumes and no Session Manager call for it, and the whole list of calls is exactly the three the spec gives, exit 0" @('status', '-All') @{
    Exit = 0; Calls = $callsAll
    Check = { param($run, $started)
      $digits = $iGone.Substring(2)
      $mine = @(Get-AwsCalls | Where-Object { $_.Text -match [regex]::Escape($digits) })
      if ($mine.Count -ne 1) { "$($mine.Count) AWS calls name the going-away host's instance or volume, not 1" }
      elseif ($mine[0].Text -cne (Get-CallDescribeAll @($idBox, $iGone, $iNext))) { 'The one call that names the going-away host is not the ec2 describe-instances of the three hosts' }
      if (@(Get-AwsCalls | Where-Object { $_.Text -cmatch '^ec2 describe-volumes .*' + [regex]::Escape((Get-VolumeOf $iGone)) }).Count -gt 0) { 'A volume was read for the going-away host' }
      if (@(Get-AwsCalls | Where-Object { $_.Text -cmatch '^ssm ' -and $_.Text -match [regex]::Escape($digits) }).Count -gt 0) { 'A Session Manager call was made for the going-away host' }
    } } -Setup { & $setHosts 'terminated' @() }

  # A stopped machine with a known root name and no mapping there still has a state and leases.
  $stopped = @("Instance  $iGone", 'State     stopped', 'Type      m9g.xlarge', "Disk      put away, 8.5 of 12 GiB, since $since", 'SSM       -')
  Test-HostCase "${secS}: a stopped host with only a data disk keeps its state and lease count without a volume or SSM call" @('status', '-All') @{
    Exit = 0; Calls = $callsAll + @($snapshotCall)
    Stderr = (Join-Lines (Join-Parts @((Get-RunningPart 'swimcoach' $idBox), (@(Get-HostLineOf 'agentspace') + $stopped + @('Leases    1 live')), (Get-RunningPart 'zeta' $iNext)))) } -Setup {
    & $setHosts 'stopped' @((New-VolumeMapping '/dev/sdf' $iGone))
  }
  Test-HostCase "${secP}: a stopped host with no mappings reports the matching boot snapshot" @('status', '-Host', 'agentspace') @{
    Exit = 0; Calls = @((Get-CallDescribe $iGone), $snapshotCall)
    Stderr = (Join-Lines $stopped) } -Setup {
    Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'ready' -InstanceId $iGone))
    Set-AwsScenario @{ 'ec2 describe-snapshots' = @(New-Step $saved); "ec2 describe-instances $iGone" = @(New-Step (New-DescribeDoc -Id $iGone -State 'stopped' -Mappings @())) }
  }

  # ============ Controls: a missing or malformed root still fails here ============
  $controlSetup = {
    param([string]$State, $Mappings)
    & $setHosts $State $Mappings
  }
  $failedAll = Join-Lines (Join-Parts @((Get-RunningPart 'swimcoach' $idBox), @((Get-HostLineOf 'agentspace'), $script:Unexpected), (Get-RunningPart 'zeta' $iNext), @('agentspace: 1 of 3 hosts failed.')))
  foreach ($c in @(
      @{ State = 'running'; Mappings = @(); What = 'an empty BlockDeviceMappings' },
      @{ State = 'running'; Mappings = @((New-NoVolumeMapping '/dev/sda1')); What = 'a mapping at the root device whose Ebs has no VolumeId' },
      @{ State = 'pending'; Mappings = @(); What = 'an empty BlockDeviceMappings' },
      @{ State = 'stopping'; Mappings = @(); What = 'an empty BlockDeviceMappings' },
      @{ State = 'stopped'; Mappings = @((New-NoVolumeMapping)); What = 'a root mapping with no VolumeId' })) {
    $cState = $c.State; $cMappings = $c.Mappings
    Test-HostCase "${secS}: [control] a $cState instance with $($c.What) still fails its part alone with the message about BlockDeviceMappings[].Ebs.VolumeId, no five lines for it, the other hosts are reported, and 1 of 3 hosts failed ends the report, exit 1" @('status', '-All') @{
      Exit = 1
      Calls = $callsAll
      Stderr = $failedAll } -Setup { & $controlSetup $cState $cMappings }
  }
  Test-HostCase "${secP}: [control] status -Host <project> for a running instance with an empty BlockDeviceMappings still fails with the message about BlockDeviceMappings[].Ebs.VolumeId, exit 1" @('status', '-Host', 'agentspace') @{
    Exit = 1; Calls = @((Get-CallDescribe $iGone))
    Stderr = ($script:Unexpected + "`n") } -Setup {
    Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'ready' -InstanceId $iGone))
    Set-AwsScenario @{ "ec2 describe-instances $iGone" = @(New-Step (New-DescribeDoc -Id $iGone -State 'running' -Mappings @())) }
  }
}
Exit-ConformanceRun
