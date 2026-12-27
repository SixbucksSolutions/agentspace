#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the speed a full provisioning run gives the host's boot disk (E1.16-T02-S02, #0609;
# D222 V2 and V3; docs/operator.md, "The boot disk's speed"; docs/conformance.md, "E1.16-T02-S02's cases and
# plants"), on a linux/arm64 and a windows/amd64 host. The program under test is the one AGENTSPACE_OPERATOR_CMD
# names; unset, it takes its default from conformance/defaults.ps1.
#
# What it does: it runs `provision -Host agentspace` in a throwaway home with the stand-ins of
# host-provision-common.ps1, whose `aws` answers the boot disk's read, its last change and its change as each case
# says, and judges the calls, their arguments and order, the log, stderr, the note, the lease, the record and the
# exit code.
#
# Cases (the IDs are this file's own, in each result's name; `lin` and `win` name the platform):
#   BD1  A 12 GiB disk at AWS's default speed is raised to 6,000 IOPS and 1,000 MiB/s, after the start and before
#        the sync (lin, win).
#   BD2  A 100 GiB disk at the default speed is raised to 16,000 IOPS and 1,000 MiB/s (lin).
#   BD3  A disk that has both figures already gets no other call and no line: a 100 GiB one (a), a 12 GiB one at
#        6,000 (b) (lin).
#   BD4  A disk with more IOPS than its target and less throughput keeps its IOPS (lin).
#   BD5  A change that has not failed and holds the target is left to work, under way (a) or completed with the old
#        figures still shown (b); a failed one is asked again (c) (lin).
#   BD6  AWS's refusal of the change is one warning and one line, and the run goes on to a ready host and a placed
#        lease (lin, win).
#   BD7  A read that fails (a), of the volume, and (b), of its changes (lin).
#   BD8  A volume that is not gp3 is left (lin).
#   BD9  An answer with no volume (a), with two (b), or with a volume ID not of AWS's form (c) (lin).
#   BD10 A quick start makes no call for the boot disk (lin, win).
#
# Each case's tag is in the form scripts\plant-verdict.ps1 reads: `(plant <id>)` for one it MUST fail under
# (conformance/operator/plants), or `(no plant: <why>)`.
#
# SAFETY. See test-unmet-host-provision.ps1: the harness's isolation, the AWS gate, made-up IDs, stand-ins for
# `aws`, `ssh`, `scp`, `curl` and `go`. A failure reason never quotes the program's output but for the spec's own
# lines.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-boot-disk.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#the-boot-disks-speed'

$hostId = $script:HpHostId
$volume = 'vol' + '-' + '0e0e0e0e0e0e0e0e0'
$zone = 'us-east-2a'
$lin = @{ Tag = 'lin'; Platform = 'linux/arm64'; Extra = @(); HostName = 'agentspace'; Stack = 'agentspace-host-agentspace'; Type = 'c9g.xlarge'; User = 'ubuntu'; Profile = 'agent-linux'; Size = 'm' }
$win = @{ Tag = 'win'; Platform = 'windows/amd64'; Extra = @('-Platform', 'windows/amd64'); HostName = 'agentspace.windows-amd64'; Stack = 'agentspace-windows-amd64-host-agentspace'; Type = 'm8a.4xlarge'; User = 'agent'; Profile = 'agent-windows'; Size = 'xl' }
$idLease = '55555555-aaaa-4555-8555-555555555555'
$readArguments = @('--filters', "Name=attachment.instance-id,Values=$hostId", 'Name=attachment.device,Values=/dev/sda1')
$changesArguments = @('--filters', "Name=volume-id,Values=$volume")

# ---- The answers --------------------------------------------------------------------------------------------------
function New-BdVolume([int]$Size, [int]$Iops, [int]$Mbps, [string]$Type = 'gp3', [string]$Id = $volume) {
  [ordered]@{ VolumeId = $Id; VolumeType = $Type; Size = $Size; Iops = $Iops; Throughput = $Mbps; State = 'in-use'; Attachments = @([ordered]@{ VolumeId = $Id; InstanceId = $hostId; State = 'attached'; Device = '/dev/sda1' }) }
}
function New-BdRead([object[]]$Volumes) { New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ Volumes = @($Volumes) })) }
function New-BdChanges([object[]]$Changes) { New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ VolumesModifications = @($Changes) })) }
function New-BdChange([string]$State, [int]$Iops, [int]$Mbps) { [ordered]@{ VolumeId = $volume; ModificationState = $State; TargetSize = 12; TargetIops = $Iops; TargetThroughput = $Mbps } }
$changed = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ VolumeModification = [ordered]@{ VolumeId = $volume; ModificationState = 'modifying' } }))
$refused = New-HpStep '' 'An error occurred (RequestLimitExceeded) when calling the planted operation: planted' 254

# ---- The home and the runs -----------------------------------------------------------------------------------------
function Initialize-BdHome($H, $Pf) {
  $record = '{"project":"agentspace",' + $(if ($Pf.Platform -cne 'linux/arm64') { '"platform":"' + $Pf.Platform + '",' }) + '"stack":"' + $Pf.Stack + '","state":"ready","instance_id":"' + $hostId + '","instance_type":"' + $Pf.Type + '","last_attempt_at":"2026-01-01T00:00:00Z"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  New-HpClaudeMd $H
}
# One pending lease of no disk, so that a run shows what becomes of its placing.
function Set-BdLease($H, $Pf) {
  Set-HpLeases $H @([ordered]@{ id = $idLease; project = 'agentspace'; state = 'pending'; platform = $Pf.Platform; profile = $Pf.Profile; size = $Pf.Size; ttl_seconds = 3600; created_at = '2026-12-27T00:00:00Z'; driver = 'ec2' })
}
function Set-BdScenario($H, $S, $Pf, [hashtable]$Boot = @{}) {
  $describe = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ State = @{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; Placement = @{ AvailabilityZone = $zone } }) }) })
  $aws = @{
    'cloudformation describe-stacks' = @((New-HpStack $Pf.Stack 'UPDATE_COMPLETE' $hostId $Pf.Type))
    'cloudformation deploy'          = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'         = @($describe)
  }
  foreach ($k in $Boot.Keys) { $aws[$k] = @($Boot[$k]) }
  Set-HpScenario -H $H -S $S -LockProject $Pf.HostName -Scenario @{ aws = $aws; rules = @((Get-HpBootstrapRule)) }
}
function Invoke-BdRun($H, $S, $Pf) { Invoke-HpOperator -H $H -S $S -Arguments (@('provision', '-Host', 'agentspace') + $Pf.Extra) -Timeout 300 }
function Get-BdRecord($H, $Pf) {
  foreach ($r in @(Read-HpHosts $H)) {
    $pl = if ($r.ContainsKey('platform')) { $r['platform'] } else { 'linux/arm64' }
    if ($r['project'] -ceq 'agentspace' -and $pl -ceq $Pf.Platform) { return $r }
  }
  $null
}
function Get-BdShape($Log) {
  (@($Log.Lines | ForEach-Object { if (-not $_.Ok -and $_.Raw -cnotmatch 'Z boot-disk (raised|failed)\b') { '?' + (ConvertTo-HpMasked $_.Raw) } elseif (-not $_.Ok) { 'boot-disk ' + ([regex]::Match($_.Raw, 'Z boot-disk (raised|failed)').Groups[1].Value) } else { "$($_.Step) $($_.Outcome)" } })) -join ','
}
function Get-BdBootLines($Log) { @($Log.Lines | ForEach-Object { $m = [regex]::Match($_.Raw, '\A\S+Z (boot-disk .*)\z'); if ($m.Success) { $m.Groups[1].Value } }) }
# The calls of the boot disk, in order: each as its operation and its arguments after the output's form.
function Get-BdCalls($Calls) {
  @($Calls | Where-Object { $_['kind'] -ceq 'aws' -and @($_['a'])[1] -cin 'describe-volumes', 'describe-volumes-modifications', 'modify-volume', 'create-volume', 'attach-volume', 'detach-volume', 'delete-volume' })
}
# The arguments of a call without the service, the operation, the region and the output's form.
function Get-BdRest($Call) {
  $a = @($Call['a']); $rest = [System.Collections.Generic.List[string]]::new()
  for ($i = 2; $i -lt $a.Count; $i++) { if ($a[$i] -cin '--region', '--output') { $i++ } else { $rest.Add($a[$i]) } }
  , $rest.ToArray()
}
# The problems of the boot disk's calls: the read, then the changes' read when -Changes, then the change when
# -Iops is given, and nothing else.
function Add-BdCallProblems($P, $Calls, [switch]$Changes, [int]$Iops = 0, [int]$Mbps = 0) {
  $want = @(, (@('describe-volumes') + $readArguments))
  if ($Changes) { $want += , (@('describe-volumes-modifications') + $changesArguments) }
  if ($Iops) { $want += , @('modify-volume', '--volume-id', $volume, '--iops', "$Iops", '--throughput', "$Mbps") }
  $got = @(Get-BdCalls $Calls | ForEach-Object { , (@(@($_['a'])[1]) + (Get-BdRest $_)) })
  $g = @($got | ForEach-Object { $_ -join ' ' }); $w = @($want | ForEach-Object { $_ -join ' ' })
  if (($g -join "`n") -cne ($w -join "`n")) { $P.Add("The boot disk's calls are not $(($w | ForEach-Object { $_.Split(' ')[0] }) -join ', ') with their arguments: $($g.Count) calls, $(($g | ForEach-Object { $_.Split(' ')[0] }) -join ', ')") }
  $region = @(Get-BdCalls $Calls | Where-Object { $a = @($_['a']); $a[[Array]::IndexOf($a, '--region') + 1] -cne 'us-east-2' })
  if ($region.Count) { $P.Add('A call for the boot disk is not in the host''s region') }
}
# What a run whose boot disk was not the matter leaves: exit 0, the lease placed, the host ready with its success,
# no note.
function Add-BdRunProblems($P, $H, $Pf, $Run) {
  Add-HpRunProblems $P $Run 0
  $l = @(Read-HpLeases $H | Where-Object { $_['id'] -ceq $idLease })[0]
  if ($null -eq $l -or $l['state'] -cne 'ready') { $P.Add('The pending lease was not placed') }
  $r = Get-BdRecord $H $Pf
  if ($null -eq $r -or $r['state'] -cne 'ready' -or -not $r.ContainsKey('last_success_at') -or -not $r.ContainsKey('full_run_at')) { $P.Add('The host is not ready with last_success_at and full_run_at') }
  if (Test-Path -LiteralPath (Join-Path (Get-HpHostFolder $H $Pf.HostName) 'run-refused')) { $P.Add('A note was left') }
}
function Get-BdWarnings($Run) {
  $lines = Get-HpLines $Run.Stderr
  @($lines | Where-Object { $_ -clike 'agentspace: The boot disk of *' })
}
function Add-BdNoLineProblems($P, $H, $Pf, $Run) {
  $lines = @(Get-BdBootLines (Read-HpLog $H $Pf.HostName))
  if ($lines.Count) { $P.Add("The log has $($lines.Count) boot-disk lines") }
  if (@(Get-BdWarnings $Run).Count) { $P.Add('A warning about the boot disk was printed') }
}
# One line `boot-disk failed reason=<why>` and one warning with the same why, with no prefix and no last period.
function Add-BdFailedProblems($P, $H, $Pf, $Run, [string]$Holds = '') {
  $lines = @(Get-BdBootLines (Read-HpLog $H $Pf.HostName))
  if ($lines.Count -ne 1 -or $lines[0] -cnotmatch '\Aboot-disk failed reason=\S') { $P.Add("The log has not one line boot-disk failed reason=<why>: it has $($lines.Count) boot-disk lines"); return }
  $why = $lines[0].Substring('boot-disk failed reason='.Length)
  if ($Holds -and -not $why.Contains($Holds)) { $P.Add("The reason does not hold $Holds") }
  $warnings = @(Get-BdWarnings $Run)
  $bare = $why.TrimEnd('.')
  $want = "agentspace: The boot disk of '$($Pf.HostName)' was not given its speed: $bare; the next full run tries again."
  if ($warnings.Count -ne 1) { $P.Add("There are $($warnings.Count) warnings about the boot disk, not 1") }
  elseif ($warnings[0] -cne $want) { $P.Add("The warning is not agentspace: The boot disk of '<host>' was not given its speed: <the log's reason, no last period>; the next full run tries again.: it has $($warnings[0].Length) characters, not $($want.Length)") }
}

# One full run of a home with one pending lease: the boot disk answered as -Boot says, then the check.
function Invoke-BdCase($Pf, [string]$Name, [hashtable]$Boot, [scriptblock]$Check) {
  Invoke-HpInHome -Name "${sec}: $Name" -Body {
    param($h, $s)
    Initialize-BdHome $h $Pf
    Set-BdLease $h $Pf
    Set-BdScenario $h $s $Pf $Boot
    $r = Invoke-BdRun $h $s $Pf
    $p = New-HpProblems
    & $Check $p $h $s $r
    Write-HpProblems "${sec}: $Name" $p
  }
}

foreach ($pf in $lin, $win) {
  $t = $pf.Tag
  Invoke-BdCase $pf "BD1 $t a 12 GiB disk at 3,000 IOPS and 125 MiB/s is raised to 6,000 and 1,000 right after the start and before the sync's first ssh or scp, and logged (no plant: none made for the target or the place in the run)" `
    @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125))); 'ec2 describe-volumes-modifications' = (New-BdChanges @()); 'ec2 modify-volume' = $changed } {
    param($p, $h, $s, $r)
    Add-BdRunProblems $p $h $pf $r
    $calls = @(Get-HpCalls $s)
    Add-BdCallProblems $p $calls -Changes -Iops 6000 -Mbps 1000
    $lines = @(Get-BdBootLines (Read-HpLog $h $pf.HostName))
    if ($lines.Count -ne 1 -or $lines[0] -cne 'boot-disk raised iops=6000 mbps=1000') { $p.Add('The log has not the one line boot-disk raised iops=6000 mbps=1000') }
    $shape = Get-BdShape (Read-HpLog $h $pf.HostName)
    if ($shape -cnotmatch ',start done,boot-disk raised,sync done,') { $p.Add("The line is not between start done and sync done: $shape") }
    if (@(Get-BdWarnings $r).Count) { $p.Add('A warning about the boot disk was printed') }
    $first = -1; $modify = -1; $start = -1
    for ($i = 0; $i -lt $calls.Count; $i++) {
      if ($first -lt 0 -and $calls[$i]['kind'] -cin 'ssh', 'scp') { $first = $i }
      if ($calls[$i]['kind'] -ceq 'aws' -and @($calls[$i]['a'])[1] -ceq 'modify-volume') { $modify = $i }
      if ($start -lt 0 -and $calls[$i]['kind'] -ceq 'aws' -and @($calls[$i]['a'])[1] -ceq 'describe-instances') { $start = $i }
    }
    if ($modify -lt 0 -or $first -lt 0 -or $modify -gt $first) { $p.Add('The change did not come before the first ssh or scp') }
    if ($start -lt 0 -or $start -gt $modify) { $p.Add('The change did not come after the start') }
  }
}

Invoke-BdCase $lin 'BD2 lin a 100 GiB disk at 3,000 IOPS and 125 MiB/s is raised to 16,000 and 1,000 (no plant: bd1 asks the same of a disk this large)' `
  @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 100 3000 125))); 'ec2 describe-volumes-modifications' = (New-BdChanges @()); 'ec2 modify-volume' = $changed } {
  param($p, $h, $s, $r)
  Add-BdRunProblems $p $h $lin $r
  Add-BdCallProblems $p (Get-HpCalls $s) -Changes -Iops 16000 -Mbps 1000
  $lines = @(Get-BdBootLines (Read-HpLog $h $lin.HostName))
  if ($lines.Count -ne 1 -or $lines[0] -cne 'boot-disk raised iops=16000 mbps=1000') { $p.Add('The log has not the one line boot-disk raised iops=16000 mbps=1000') }
}

foreach ($case in @(
    @{ Id = 'BD3a'; V = (New-BdVolume 100 16000 1000); Say = 'a 100 GiB disk at 16,000 and 1,000' },
    @{ Id = 'BD3b'; V = (New-BdVolume 12 6000 1000); Say = 'a 12 GiB disk at 6,000 and 1,000' })) {
  Invoke-BdCase $lin "$($case.Id) lin $($case.Say) is left as it is, with no other call and no line (no plant: none made for a disk that has its speed)" `
    @{ 'ec2 describe-volumes' = (New-BdRead @($case.V)) } {
    param($p, $h, $s, $r)
    Add-BdRunProblems $p $h $lin $r
    Add-BdCallProblems $p (Get-HpCalls $s)
    Add-BdNoLineProblems $p $h $lin $r
  }
}

Invoke-BdCase $lin 'BD4 lin a 12 GiB disk with 10,000 IOPS and 125 MiB/s keeps its IOPS and is given 1,000 MiB/s (no plant: none made for the larger figure)' `
  @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 10000 125))); 'ec2 describe-volumes-modifications' = (New-BdChanges @()); 'ec2 modify-volume' = $changed } {
  param($p, $h, $s, $r)
  Add-BdRunProblems $p $h $lin $r
  Add-BdCallProblems $p (Get-HpCalls $s) -Changes -Iops 10000 -Mbps 1000
}

foreach ($case in @(
    @{ Id = 'BD5a'; C = (New-BdChange 'modifying' 6000 1000); Say = 'a change under way that holds the target is left to work, with no change and no line' },
    @{ Id = 'BD5b'; C = (New-BdChange 'completed' 6000 1000); Say = 'a completed change that holds the target, the old figures still shown, is not asked again' })) {
  Invoke-BdCase $lin "$($case.Id) lin $($case.Say) (no plant: none made for a change that is there)" `
    @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125))); 'ec2 describe-volumes-modifications' = (New-BdChanges @($case.C)) } {
    param($p, $h, $s, $r)
    Add-BdRunProblems $p $h $lin $r
    Add-BdCallProblems $p (Get-HpCalls $s) -Changes
    Add-BdNoLineProblems $p $h $lin $r
  }
}
Invoke-BdCase $lin 'BD5c lin a failed change is no reason to leave the disk, which is asked again (no plant: none made for a failed change)' `
  @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125))); 'ec2 describe-volumes-modifications' = (New-BdChanges @((New-BdChange 'failed' 6000 1000))); 'ec2 modify-volume' = $changed } {
  param($p, $h, $s, $r)
  Add-BdRunProblems $p $h $lin $r
  Add-BdCallProblems $p (Get-HpCalls $s) -Changes -Iops 6000 -Mbps 1000
}

foreach ($pf in $lin, $win) {
  Invoke-BdCase $pf "BD6 $($pf.Tag) AWS's refusal of the change is one line and one warning, and the run goes on to place its lease, exit 0, with no note (plant ld3-boot-refusal-fails-run)" `
    @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125))); 'ec2 describe-volumes-modifications' = (New-BdChanges @()); 'ec2 modify-volume' = $refused } {
    param($p, $h, $s, $r)
    Add-BdRunProblems $p $h $pf $r
    Add-BdCallProblems $p (Get-HpCalls $s) -Changes -Iops 6000 -Mbps 1000
    Add-BdFailedProblems $p $h $pf $r 'RequestLimitExceeded'
    $shape = Get-BdShape (Read-HpLog $h $pf.HostName)
    if ($shape -cnotmatch ',start done,boot-disk failed,sync done,') { $p.Add("The line is not between start done and sync done: $shape") }
  }
}

foreach ($case in @(
    @{ Id = 'BD7a'; Boot = @{ 'ec2 describe-volumes' = $refused }; Changes = $false; Say = 'a read of the volume that fails'; Holds = 'RequestLimitExceeded'; Plant = 'plant ld3-boot-refusal-fails-run' },
    @{ Id = 'BD7b'; Boot = @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125))); 'ec2 describe-volumes-modifications' = $refused }; Changes = $true; Say = 'a read of its changes that fails'; Holds = 'RequestLimitExceeded'; Plant = 'plant ld3-boot-refusal-fails-run' },
    @{ Id = 'BD8'; Boot = @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 100 0 'gp2'))) }; Changes = $false; Say = 'a volume that is not gp3'; Holds = ''; Plant = 'plant ld3-boot-refusal-fails-run' },
    @{ Id = 'BD9a'; Boot = @{ 'ec2 describe-volumes' = (New-BdRead @()) }; Changes = $false; Say = 'an answer with no volume'; Holds = ''; Plant = 'plant ld3-boot-refusal-fails-run' },
    @{ Id = 'BD9b'; Boot = @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125), (New-BdVolume 12 3000 125 'gp3' ('vol' + '-' + '0f0f0f0f0f0f0f0f0')))) }; Changes = $false; Say = 'an answer with two volumes'; Holds = ''; Plant = 'plant ld3-boot-refusal-fails-run' },
    @{ Id = 'BD9c'; Boot = @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125 'gp3' 'vol-NOT;hex'))) }; Changes = $false; Say = 'a volume ID not of the form vol-<hex>'; Holds = ''; Plant = 'plant ld3-boot-refusal-fails-run' })) {
  Invoke-BdCase $lin "$($case.Id) lin $($case.Say) is one line and one warning with no change, and the run goes on, exit 0 ($($case.Plant))" $case.Boot {
    param($p, $h, $s, $r)
    Add-BdRunProblems $p $h $lin $r
    Add-BdCallProblems $p (Get-HpCalls $s) -Changes:$case.Changes
    Add-BdFailedProblems $p $h $lin $r $case.Holds
  }
}

foreach ($pf in $lin, $win) {
  Invoke-HpInHome -Name "${sec}: BD10 $($pf.Tag)" -Body {
    param($h, $s)
    $p = New-HpProblems
    Initialize-BdHome $h $pf
    Set-BdScenario $h $s $pf
    $r = Invoke-BdRun $h $s $pf
    if ($r.ExitCode -ne 0) { $p.Add("The first run, a full one, exited $($r.ExitCode)") }
    if (@(Get-BdCalls (Get-HpCalls $s)).Count -ne 1) { $p.Add('The full run did not read the boot disk once, so nothing shows what a quick start leaves out') }
    Remove-HpPath -H $h -Path (Get-HpLogFile $h $pf.HostName)
    Set-BdLease $h $pf
    Set-BdScenario $h $s $pf @{ 'ec2 describe-volumes' = (New-BdRead @((New-BdVolume 12 3000 125))) }
    $r = Invoke-BdRun $h $s $pf
    Add-BdRunProblems $p $h $pf $r
    $shape = Get-BdShape (Read-HpLog $h $pf.HostName)
    if ($shape -cnotmatch '\Arun begun,quick begun,') { $p.Add("The next run was not a quick start: $shape") }
    if (@(Get-BdCalls (Get-HpCalls $s)).Count) { $p.Add("A quick start made $(@(Get-BdCalls (Get-HpCalls $s)).Count) calls for a volume") }
    Add-BdNoLineProblems $p $h $pf $r
    Write-HpProblems "${sec}: BD10 $($pf.Tag) a quick start makes no call for the boot disk, whatever its speed (no plant: none made for a quick start)" $p
  }
}

Exit-ConformanceRun
