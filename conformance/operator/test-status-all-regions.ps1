#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the AWS calls `status -All` makes (docs/operator.md, "status -All", "Every host at
# once: -All", "Calls by command", "AWS failures"; D191, I1 to I3). Card #0513 (E1.13-T01-S03).
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh` and `scp` that log
# every call and answer from files beside them (conformance/operator/host-commands-common.ps1), over a host
# registry the case writes and no lease state file. Each case compares the AWS CLI calls, in order and
# exactly, stderr exactly, stdout (empty) and the exit code.
#
# Cases, by their number:
#   1   One region of 8 hosts: 3 calls with 3 running, 2 with none running, 1 with every instance
#       terminated and no volume, and no call when no record has or needs an instance ID.
#   2   Two regions interleaved in the registry: each region's three calls together, each naming its
#       region, and the report in the registry's order.
#   3   Answers in another order than asked, with a foreign element, an element with no ID and a second
#       element for one ID.
#   4   An instance in no element of the answer fails its own part alone and is in no later call, and an
#       answer with no Reservations array, or an empty one, fails each host of the region.
#   5   A running instance with no root volume fails alone beside a terminated one, which is reported.
#   6   Each member missing in turn: that host alone, and a running host no Session Manager element names
#       reads `not yet`.
#   7   A failed call of each of the three kinds in the first region.
#   8   An expired sign-in at each of the four calls, and at the second region's first call.
#   9   A ready record with no instance ID: its stack read comes first, and a failed one costs it alone.
#
# A case's name ends with the plants it MUST fail under (conformance/operator/plants/README.md).
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. Every instance and volume ID is made up, and a
# failure reason never quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-status-all-regions.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'
$script:SignIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$script:NoCredentials = 'Unable to locate credentials. You can configure credentials by running "aws login".'

# ---- The hosts: a spec per host ----
# P project, Id the instance ID, S the instance's state, R the record's region, Reg the record's state,
# NoId a record with no instance_id, Vol whether the instance has its root volume.
function New-RegionHost {
  param([string]$P, [string]$Id = '', [string]$S = 'running', [string]$R = 'us-east-2', [string]$Reg = 'ready', [switch]$NoId, [switch]$NoVolume)
  @{ P = $P; Id = $Id; S = $S; R = $R; Reg = $Reg; NoId = [bool]$NoId; Vol = -not $NoVolume }
}
function Get-RegionRecord($Spec) {
  $id = if ($Spec.NoId) { '' } else { $Spec.Id }
  New-HostRecord -Project $Spec.P -State $Spec.Reg -InstanceId $id -Region $Spec.R -LastAttempt $(if ($Spec.Reg -ceq 'ready') { '' } else { '2026-01-01T00:00:00Z' })
}
# The answers of the healthy instance of each spec that has one. A terminated instance holds no volume.
function Get-RegionAnswers($Specs) {
  $sc = @{}
  foreach ($s in $Specs) {
    if (-not $s.Id) { continue }
    $sc = Merge-Scenario $sc (Get-HealthyAnswers -Id $s.Id -State $s.S)
    if (-not $s.Vol) {
      $doc = (New-InstanceDoc -Id $s.Id -State $s.S) -replace '"BlockDeviceMappings":\[.*?\}\}\]', '"BlockDeviceMappings":[]'
      $sc["ec2 describe-instances $($s.Id)"] = @(New-Step $doc)
      $sc.Remove("ec2 describe-volumes $(Get-VolumeOf $s.Id)")
    }
  }
  $sc
}
function Set-RegionHosts($Specs, [hashtable]$Also = @{}) {
  Set-HostsRecords @($Specs | ForEach-Object { Get-RegionRecord $_ })
  Set-AwsScenario (Merge-Scenario (Get-RegionAnswers $Specs) $Also)
}

# ---- The report's lines ----
function Get-RegionHostLine($Spec) { "Host      $($Spec.P) (agentspace-host-$($Spec.P)), $($Spec.Reg)" }
# A host's lines when its part succeeds: its Host line, then `Instance  none recorded` or the five lines.
function Get-RegionPart($Spec, [string]$Ssm = '') {
  if (-not $Spec.Id) { return @((Get-RegionHostLine $Spec), 'Instance  none recorded') }
  if (-not $Ssm) { $Ssm = if ($Spec.S -eq 'running') { 'online' } else { '-' } }
  $lines = @((Get-StatusLines $Spec.Id $Spec.S 'm9g.xlarge' 20 $Ssm) -split "`n" | Where-Object { $_ -ne '' })
  if (-not $Spec.Vol) { $lines[3] = 'Disk      -' }
  @(Get-RegionHostLine $Spec) + $lines
}
function Get-RegionFailure($Spec, [string]$Message) { @((Get-RegionHostLine $Spec), $Message) }
# The whole report: each host's part, then the lease state file's message, which every case here gets
# since it writes no such file, then the closing count when a host failed.
function Get-RegionReport([object[]]$Parts, [int]$Failed = 0, [int]$Of = 0) {
  $lines = [System.Collections.Generic.List[string]]::new()
  foreach ($part in $Parts) { foreach ($l in $part) { $lines.Add([string]$l) } }
  $lines.Add("agentspace: The lease state file $(Join-Path $script:Fx.H.StateDir 'leases.json') cannot be read: the file does not exist.")
  if ($Failed -gt 0) { $lines.Add("agentspace: $Failed of $Of hosts failed.") }
  Join-Lines $lines.ToArray()
}
# The report of a run the expired sign-in ends: the parts before it, the current host's Host line and the
# sign-in message, and nothing else.
function Get-SignInReport([object[]]$Parts, $Current) {
  $lines = [System.Collections.Generic.List[string]]::new()
  foreach ($part in $Parts) { foreach ($l in $part) { $lines.Add([string]$l) } }
  $lines.Add((Get-RegionHostLine $Current))
  $lines.Add($script:SignIn)
  Join-Lines $lines.ToArray()
}

Invoke-HostFile -FileName 'test-status-all-regions.ps1' -Body {
  param($fx)
  $s = 'operator.md#status--all'
  $e = 'operator.md#every-host-at-once--all'
  $c = 'operator.md#calls-by-command'
  $a = 'operator.md#aws-failures'
  $east1 = 'us-east-1'
  $i = 1..8 | ForEach-Object { 'i-' + ([string]$_ * 17) }
  $projects = @('swimcoach', 'agentspace', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot', 'golf')

  # ============ 1: one region ============
  $eight = @(0..7 | ForEach-Object { New-RegionHost $projects[$_] $i[$_] $(if ($_ -in 0, 3, 6) { 'running' } else { 'stopped' }) })
  Test-HostCase "${c}: 1a: status -All of 8 hosts of one region, 3 of them running, makes 3 calls: one describe-instances and one describe-volumes naming all 8 and one describe-instance-information naming the 3 running, and reports all 8 (plants rg1-per-host, rg9-ssm-all)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport @($eight | ForEach-Object { , (Get-RegionPart $_) }))
    Calls = @((Get-CallDescribeAll $i), (Get-CallVolumesAll $i), (Get-CallSsmAll @($i[0], $i[3], $i[6]))) } -Setup { Set-RegionHosts $eight }

  $stopped = @(0..7 | ForEach-Object { New-RegionHost $projects[$_] $i[$_] 'stopped' })
  Test-HostCase "${c}: 1b: with none of the 8 hosts running, status -All makes 2 calls and no Session Manager call (plants rg1-per-host, rg9-ssm-all)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport @($stopped | ForEach-Object { , (Get-RegionPart $_) }))
    Calls = @((Get-CallDescribeAll $i), (Get-CallVolumesAll $i)) } -Setup { Set-RegionHosts $stopped }

  $gone = @(0..7 | ForEach-Object { New-RegionHost $projects[$_] $i[$_] 'terminated' -NoVolume })
  Test-HostCase "${c}: 1c: with every one of the 8 instances terminated and no root volume, status -All makes 1 call, the describe-instances (plants rg1-per-host, rg9-ssm-all)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport @($gone | ForEach-Object { , (Get-RegionPart $_) }))
    Calls = @(Get-CallDescribeAll $i) } -Setup { Set-RegionHosts $gone }

  $none = @(
    (New-RegionHost 'gamma' -Reg 'creating' -NoId),
    (New-RegionHost 'delta' -Reg 'failed' -NoId -R $east1))
  Test-HostCase "${c}: 1d: a creating and a failed host with no instance ID, in two regions, need no region read: no AWS call (no plant: no edit of the story's makes a call for a region none of whose hosts needs one)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport @($none | ForEach-Object { , (Get-RegionPart $_) }))
    Calls = @() } -Setup { Set-RegionHosts $none }

  # ============ 2: two regions, interleaved ============
  $two = @(
    (New-RegionHost 'swimcoach' $i[0] 'running'),
    (New-RegionHost 'agentspace' $i[1] 'running' -R $east1),
    (New-RegionHost 'bravo' $i[2] 'stopped'),
    (New-RegionHost 'charlie' $i[3] 'running' -R $east1))
  Test-HostCase "${c}: 2: two regions interleaved in the registry make 6 calls, each region's three together when the report first reaches it, each naming its region, and the report keeps the registry's order (plants rg1-per-host, rg3-one-region, rg9-ssm-all)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport @($two | ForEach-Object { , (Get-RegionPart $_) }))
    Calls = @(
      (Get-CallDescribeAll @($i[0], $i[2])), (Get-CallVolumesAll @($i[0], $i[2])), (Get-CallSsmAll @($i[0])),
      (Get-CallDescribeAll @($i[1], $i[3]) $east1), (Get-CallVolumesAll @($i[1], $i[3]) $east1), (Get-CallSsmAll @($i[1], $i[3]) $east1)) } -Setup { Set-RegionHosts $two }

  # ============ 3: answers matched by ID ============
  $three = @((New-RegionHost 'swimcoach' $i[0]), (New-RegionHost 'agentspace' $i[1]), (New-RegionHost 'bravo' $i[2]))
  $types = @('m9g.large', 'm9g.xlarge', 'm9g.2xlarge')
  $sizes = @(21, 22, 23)
  $pings = @('Online', 'ConnectionLost', 'Online')
  $foreign = 'i-99999999999999999'
  # One element of each answer, taken out of the document a single instance gets.
  $element = {
    param([string]$Doc, [string]$Member)
    $m = [System.Text.Json.JsonDocument]::Parse($Doc).RootElement.GetProperty($Member)
    $m[0].GetRawText()
  }
  $instance = {
    param([string]$Id, [string]$Type)
    $doc = New-InstanceDoc -Id $Id -Type $Type
    $r = & $element $doc 'Reservations'
    $r
  }
  $instances = @(
    ((& $instance $foreign 'm9g.16xlarge')),
    # An element with no InstanceId is ignored.
    ((& $instance $foreign 'm9g.8xlarge') -replace '"InstanceId":"[^"]*",', ''),
    (& $instance $i[2] $types[2]), (& $instance $i[1] $types[1]), (& $instance $i[0] $types[0]),
    (& $instance $i[0] 'm9g.4xlarge'))
  $volumes = @(
    (& $element (New-VolumesDoc -Id $foreign -Size 90) 'Volumes'),
    ((& $element (New-VolumesDoc -Id $foreign -Size 91) 'Volumes') -replace '"VolumeId":"[^"]*",', ''),
    (& $element (New-VolumesDoc -Id $i[2] -Size $sizes[2]) 'Volumes'),
    (& $element (New-VolumesDoc -Id $i[1] -Size $sizes[1]) 'Volumes'),
    (& $element (New-VolumesDoc -Id $i[0] -Size $sizes[0]) 'Volumes'),
    (& $element (New-VolumesDoc -Id $i[0] -Size 99) 'Volumes'))
  $informations = @(
    (& $element (New-SsmDoc -Id $foreign -Ping 'Inactive') 'InstanceInformationList'),
    ((& $element (New-SsmDoc -Id $foreign -Ping 'Inactive') 'InstanceInformationList') -replace '"InstanceId":"[^"]*",', ''),
    (& $element (New-SsmDoc -Id $i[2] -Ping $pings[2]) 'InstanceInformationList'),
    (& $element (New-SsmDoc -Id $i[1] -Ping $pings[1]) 'InstanceInformationList'),
    (& $element (New-SsmDoc -Id $i[0] -Ping $pings[0]) 'InstanceInformationList'),
    (& $element (New-SsmDoc -Id $i[0] -Ping 'ConnectionLost') 'InstanceInformationList'))
  $shuffled = @{
    'ec2 describe-instances' = @(New-Step ('{"Reservations":[' + ($instances -join ',') + ']}'))
    'ec2 describe-volumes' = @(New-Step ('{"Volumes":[' + ($volumes -join ',') + ']}'))
    'ssm describe-instance-information' = @(New-Step ('{"InstanceInformationList":[' + ($informations -join ',') + ']}'))
  }
  $shuffledParts = @(0..2 | ForEach-Object {
      $ssm = if ($pings[$_] -eq 'Online') { 'online' } else { 'not yet' }
      $lines = @((Get-StatusLines $i[$_] 'running' $types[$_] $sizes[$_] $ssm) -split "`n" | Where-Object { $_ -ne '' })
      , (@(Get-RegionHostLine $three[$_]) + $lines)
    })
  Test-HostCase "${c}: 3: answers in another order than asked, with a foreign element, an element with no ID and a second element for one ID, are matched by ID: each host gets its own type, size and Session Manager state, from the first element with its ID (plants rg1-per-host, rg2-by-position, rg13-last-wins, rg14-volumes-by-position, rg16-ssm-by-position)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport $shuffledParts)
    Calls = @((Get-CallDescribeAll @($i[0..2])), (Get-CallVolumesAll @($i[0..2])), (Get-CallSsmAll @($i[0..2]))) } -Setup { Set-RegionHosts $three $shuffled }

  # ============ 4: an instance in no element ============
  Test-HostCase "${c}: 4: an instance in no element of the describe-instances answer fails its own part alone with Instance <id> was not found., is in no later call, and the hosts beside it are reported (plants rg1-per-host, rg2-by-position, rg10-old-absent)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @((Get-RegionPart $three[0]), (Get-RegionFailure $three[1] "agentspace: Instance $($i[1]) was not found."), (Get-RegionPart $three[2])) 1 3)
    Calls = @((Get-CallDescribeAll @($i[0..2])), (Get-CallVolumesAll @($i[0], $i[2])), (Get-CallSsmAll @($i[0], $i[2]))) } -Setup {
    Set-RegionHosts $three
    $sc = Get-RegionAnswers $three
    $sc.Remove("ec2 describe-instances $($i[1])")
    Set-AwsScenario $sc
  }

  $allThree = @((New-RegionHost 'swimcoach' $i[0]), (New-RegionHost 'agentspace' $i[1]), (New-RegionHost 'bravo' $i[2]))
  $noArray = 'agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].State.Name.'
  Test-HostCase "${c}: 4b: a describe-instances answer with no Reservations array fails each host of the region with State.Name's message and makes no later call for it: 3 of 3 hosts failed (plants rg1-per-host, rg7-first-only, rg15-no-reservations)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @($allThree | ForEach-Object { , (Get-RegionFailure $_ $noArray) }) 3 3)
    Calls = @(Get-CallDescribeAll @($i[0..2])) } -Setup { Set-RegionHosts $allThree @{ 'ec2 describe-instances' = @(New-Step '{}') } }
  Test-HostCase "${c}: 4c: a describe-instances answer with an empty Reservations array fails each host of the region with Instance <id> was not found. and makes no later call for it: 3 of 3 hosts failed (plants rg1-per-host, rg10-old-absent)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @(0..2 | ForEach-Object { , (Get-RegionFailure $allThree[$_] "agentspace: Instance $($i[$_]) was not found.") }) 3 3)
    Calls = @(Get-CallDescribeAll @($i[0..2])) } -Setup { Set-RegionHosts $allThree @{ 'ec2 describe-instances' = @(New-Step '{"Reservations":[]}') } }

  # ============ 5: no root volume ============
  $unrooted = @((New-RegionHost 'swimcoach' $i[0]), (New-RegionHost 'agentspace' $i[1] 'running' -NoVolume), (New-RegionHost 'bravo' $i[2] 'terminated' -NoVolume))
  $noVolumeId = 'agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId.'
  Test-HostCase "${s}: 5: a running instance with no root volume fails its own part, and a terminated one with none beside it is reported with Disk - (plants rg1-per-host, rg8-bad-all, rg9-ssm-all)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @((Get-RegionPart $unrooted[0]), (Get-RegionFailure $unrooted[1] $noVolumeId), (Get-RegionPart $unrooted[2])) 1 3)
    Calls = @((Get-CallDescribeAll @($i[0..2])), (Get-CallVolumesAll @($i[0])), (Get-CallSsmAll @($i[0]))) } -Setup { Set-RegionHosts $unrooted }

  # ============ 6: each member missing in turn ============
  # The middle host's answer alone is changed. Each case gives the calls after describe-instances: a host
  # whose instance read fails is in no volumes call, and a host whose part has failed is in no Session
  # Manager call.
  $mid = @((New-RegionHost 'swimcoach' $i[0]), (New-RegionHost 'agentspace' $i[1]), (New-RegionHost 'bravo' $i[2]))
  $without = @((Get-CallDescribeAll @($i[0..2])), (Get-CallVolumesAll @($i[0], $i[2])), (Get-CallSsmAll @($i[0], $i[2])))
  $namedForVolume = @((Get-CallDescribeAll @($i[0..2])), (Get-CallVolumesAll @($i[0..2])), (Get-CallSsmAll @($i[0], $i[2])))
  $namedForAll = @((Get-CallDescribeAll @($i[0..2])), (Get-CallVolumesAll @($i[0..2])), (Get-CallSsmAll @($i[0..2])))
  $unexpected = 'agentspace: Unexpected answer from'
  $script:BadSetups = @{
    state  = { Set-BadAnswer "ec2 describe-instances $($i[1])" ((New-InstanceDoc -Id $i[1]) -replace '"State":\{"Name":"running"\}', '"State":{}') }
    type   = { Set-BadAnswer "ec2 describe-instances $($i[1])" ((New-InstanceDoc -Id $i[1]) -replace ',"InstanceType":"[^"]*"', '') }
    root   = { Set-BadAnswer "ec2 describe-instances $($i[1])" ((New-InstanceDoc -Id $i[1]) -replace ',"RootDeviceName":"[^"]*"', '') }
    volume = { Set-BadAnswer "ec2 describe-volumes $(Get-VolumeOf $i[1])" $null }
    size   = { Set-BadAnswer "ec2 describe-volumes $(Get-VolumeOf $i[1])" ((New-VolumesDoc -Id $i[1]) -replace ',"Size":20', '') }
    ping   = { Set-BadAnswer "ssm describe-instance-information $($i[1])" ((New-SsmDoc -Id $i[1]) -replace ',"PingStatus":"Online"', '') }
    absent = { Set-BadAnswer "ssm describe-instance-information $($i[1])" $null }
  }
  # Puts the healthy answers of the three hosts with one key's answer replaced, or removed when $Out is null.
  function Set-BadAnswer([string]$Key, $Out) {
    Set-RegionHosts $mid
    $sc = Get-RegionAnswers $mid
    if ($null -eq $Out) { $sc.Remove($Key) } else { $sc[$Key] = @(New-Step $Out) }
    Set-AwsScenario $sc
  }
  $members = @(
    @{ K = 'state'; N = '6a: no State.Name'; Calls = $without; Tag = 'rg1-per-host, rg8-bad-all'
      M = "$unexpected ec2 describe-instances: no Reservations[0].Instances[0].State.Name." },
    @{ K = 'type'; N = '6b: no InstanceType'; Calls = $without; Tag = 'rg1-per-host, rg8-bad-all'
      M = "$unexpected ec2 describe-instances: no Reservations[0].Instances[0].InstanceType." },
    @{ K = 'root'; N = '6c: no RootDeviceName'; Calls = $without; Tag = 'rg1-per-host, rg8-bad-all'
      M = "$unexpected ec2 describe-instances: no Reservations[0].Instances[0].RootDeviceName." },
    @{ K = 'volume'; N = '6d: a root volume in no element of the describe-volumes answer'; Calls = $namedForVolume; Tag = 'rg1-per-host, rg8-bad-all, rg14-volumes-by-position'
      M = "$unexpected ec2 describe-volumes: no Volumes[0].Size." },
    @{ K = 'size'; N = '6e: a volume with no Size'; Calls = $namedForVolume; Tag = 'rg1-per-host, rg8-bad-all'
      M = "$unexpected ec2 describe-volumes: no Volumes[0].Size." },
    @{ K = 'ping'; N = '6f: a running host''s element with no PingStatus'; Calls = $namedForAll; Tag = 'rg1-per-host, rg8-bad-all'
      M = "$unexpected ssm describe-instance-information: no InstanceInformationList[0].PingStatus." })
  foreach ($m in $members) {
    Test-HostCase "${s}: $($m.N) fails that host's part alone, the two beside it reported (plants $($m.Tag))" @('status', '-All') @{
      Exit = 1
      Stderr = (Get-RegionReport @((Get-RegionPart $mid[0]), (Get-RegionFailure $mid[1] $m.M), (Get-RegionPart $mid[2])) 1 3)
      Calls = $m.Calls } -Setup $script:BadSetups[$m.K]
  }
  Test-HostCase "${s}: 6g: a running host that no element of the describe-instance-information answer names reads SSM not yet, and no host fails (plants rg1-per-host, rg12-ssm-absent, rg16-ssm-by-position)" @('status', '-All') @{
    Exit = 0
    Stderr = (Get-RegionReport @((Get-RegionPart $mid[0]), (Get-RegionPart $mid[1] 'not yet'), (Get-RegionPart $mid[2])))
    Calls = $namedForAll } -Setup $script:BadSetups['absent']

  # ============ 7: a failed call in the first region ============
  $down = @(
    (New-RegionHost 'swimcoach' $i[0] 'running'),
    (New-RegionHost 'agentspace' $i[1] 'running' -R $east1),
    (New-RegionHost 'bravo' $i[2] 'stopped'),
    (New-RegionHost 'charlie' $i[3] 'terminated' -NoVolume))
  $east2Ids = @($i[0], $i[2], $i[3])
  $second = @((Get-CallDescribeAll @($i[1]) $east1), (Get-CallVolumesAll @($i[1]) $east1), (Get-CallSsmAll @($i[1]) $east1))
  $deniedOf = { param([string]$Operation) "An error occurred (UnauthorizedOperation) when calling the $Operation operation: You are not authorized to perform this operation." }
  $deniedI = & $deniedOf 'DescribeInstances'
  Test-HostCase "${e}: 7a: a failed describe-instances fails every host of its region with the call's message, makes no describe-volumes or Session Manager call for the region, and the second region is read and reported: 3 of 4 hosts failed (plants rg1-per-host, rg3-one-region, rg4-stop-region, rg7-first-only)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @((Get-RegionFailure $down[0] "agentspace: $deniedI"), (Get-RegionPart $down[1]), (Get-RegionFailure $down[2] "agentspace: $deniedI"), (Get-RegionFailure $down[3] "agentspace: $deniedI")) 3 4)
    Calls = (@(Get-CallDescribeAll $east2Ids) + $second) } -Setup {
    Set-RegionHosts $down @{ "ec2 describe-instances $($i[0])" = @(New-Step '' $deniedI 254) }
  }
  $deniedV = & $deniedOf 'DescribeVolumes'
  Test-HostCase "${e}: 7b: a failed describe-volumes fails each host whose volume it named, a host going away with no volume is still reported, and the second region is read: 2 of 4 hosts failed (plants rg1-per-host, rg3-one-region, rg4-stop-region, rg7-first-only, rg9-ssm-all)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @((Get-RegionFailure $down[0] "agentspace: $deniedV"), (Get-RegionPart $down[1]), (Get-RegionFailure $down[2] "agentspace: $deniedV"), (Get-RegionPart $down[3])) 2 4)
    Calls = (@((Get-CallDescribeAll $east2Ids), (Get-CallVolumesAll @($i[0], $i[2]))) + $second) } -Setup {
    Set-RegionHosts $down @{ "ec2 describe-volumes $(Get-VolumeOf $i[0])" = @(New-Step '' $deniedV 254) }
  }
  $downRunning = @(
    (New-RegionHost 'swimcoach' $i[0] 'running'),
    (New-RegionHost 'agentspace' $i[1] 'running' -R $east1),
    (New-RegionHost 'bravo' $i[2] 'stopped'),
    (New-RegionHost 'charlie' $i[3] 'running'))
  $deniedS = & $deniedOf 'DescribeInstanceInformation'
  Test-HostCase "${e}: 7c: a failed describe-instance-information fails the running hosts it named, the stopped host is still reported, and the second region is read: 2 of 4 hosts failed (plants rg1-per-host, rg3-one-region, rg4-stop-region, rg7-first-only, rg9-ssm-all)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @((Get-RegionFailure $downRunning[0] "agentspace: $deniedS"), (Get-RegionPart $downRunning[1]), (Get-RegionPart $downRunning[2]), (Get-RegionFailure $downRunning[3] "agentspace: $deniedS")) 2 4)
    Calls = (@((Get-CallDescribeAll $east2Ids), (Get-CallVolumesAll $east2Ids), (Get-CallSsmAll @($i[0], $i[3]))) + $second) } -Setup {
    Set-RegionHosts $downRunning @{ "ssm describe-instance-information $($i[0])" = @(New-Step '' $deniedS 254) }
  }

  # ============ 8: an expired sign-in ============
  $pair = @((New-RegionHost 'swimcoach' $i[0]), (New-RegionHost 'agentspace' $i[1]))
  $pairIds = @($i[0], $i[1])
  $unsigned = @(New-Step '' $script:NoCredentials 255)
  $noId = @((New-RegionHost 'swimcoach' $i[0]), (New-RegionHost 'agentspace' $i[1] -NoId), (New-RegionHost 'bravo' $i[2]))
  Test-HostCase "${a}: 8a: an expired sign-in at the stack read of a ready host with no instance ID ends status -All at once: the first host's Host line, then the sign-in message, no later call (plants rg1-per-host)" @('status', '-All') @{
    Exit = 1; Stderr = (Get-SignInReport @() $noId[0]); Calls = @(Get-CallStack 'agentspace-host-agentspace') } -Setup {
    Set-RegionHosts $noId @{ 'cloudformation describe-stacks agentspace-host-agentspace' = $unsigned }
  }
  Test-HostCase "${a}: 8b: an expired sign-in at describe-instances ends status -All at once: the Host line and the sign-in message alone (plants rg1-per-host)" @('status', '-All') @{
    Exit = 1; Stderr = (Get-SignInReport @() $pair[0]); Calls = @(Get-CallDescribeAll $pairIds) } -Setup {
    Set-RegionHosts $pair @{ "ec2 describe-instances $($i[0])" = $unsigned }
  }
  # At the two later calls the region's first host is one the call does not name, so that a sign-in failure
  # kept for the hosts it names, instead of ending the command where the report is, shows.
  $goingFirst = @((New-RegionHost 'swimcoach' $i[0] 'terminated' -NoVolume), (New-RegionHost 'agentspace' $i[1]))
  Test-HostCase "${a}: 8c: an expired sign-in at describe-volumes ends status -All at once, at the first host, which the call does not name, with no Session Manager call (plants rg1-per-host, rg5-vol-signin)" @('status', '-All') @{
    Exit = 1; Stderr = (Get-SignInReport @() $goingFirst[0]); Calls = @((Get-CallDescribeAll $pairIds), (Get-CallVolumesAll @($i[1]))) } -Setup {
    Set-RegionHosts $goingFirst @{ "ec2 describe-volumes $(Get-VolumeOf $i[1])" = $unsigned }
  }
  $stoppedFirst = @((New-RegionHost 'swimcoach' $i[0] 'stopped'), (New-RegionHost 'agentspace' $i[1]))
  Test-HostCase "${a}: 8d: an expired sign-in at describe-instance-information ends status -All at once, at the first host, which the call does not name (plants rg1-per-host, rg6-ssm-signin, rg9-ssm-all)" @('status', '-All') @{
    Exit = 1; Stderr = (Get-SignInReport @() $stoppedFirst[0]); Calls = @((Get-CallDescribeAll $pairIds), (Get-CallVolumesAll $pairIds), (Get-CallSsmAll @($i[1]))) } -Setup {
    Set-RegionHosts $stoppedFirst @{ "ssm describe-instance-information $($i[1])" = $unsigned }
  }
  $later = @(
    (New-RegionHost 'swimcoach' $i[0]),
    (New-RegionHost 'agentspace' $i[1] -R $east1),
    (New-RegionHost 'bravo' $i[2]))
  Test-HostCase "${a}: 8e: an expired sign-in at the second region's first call: the first host's part, the second host's Host line and the sign-in message, no later host, though its region was read, and no closing count (plants rg1-per-host, rg3-one-region)" @('status', '-All') @{
    Exit = 1; Stderr = (Get-SignInReport @(, (Get-RegionPart $later[0])) $later[1])
    Calls = @((Get-CallDescribeAll @($i[0], $i[2])), (Get-CallVolumesAll @($i[0], $i[2])), (Get-CallSsmAll @($i[0], $i[2])), (Get-CallDescribeAll @($i[1]) $east1)) } -Setup {
    Set-RegionHosts $later @{ "ec2 describe-instances $($i[1])" = $unsigned }
  }

  # ============ 9: a ready record with no instance ID ============
  # The registry's bytes are those of the records with the ID the stack gave written into its record alone.
  $registryAfter = {
    param($Specs)
    $recs = @($Specs | ForEach-Object { $x = $_.Clone(); $x.NoId = $false; Get-RegionRecord $x })
    if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-HostsBytes $recs))) { 'hosts.json does not hold the instance ID written into its record alone' }
  }
  $stackAnswer = @{ 'cloudformation describe-stacks agentspace-host-agentspace' = @(New-Step (New-StackDoc -StackName 'agentspace-host-agentspace' -Id $i[1])) }
  Test-HostCase "${c}: 9a: a ready record with no instance ID has its stack read first, its ID is named in the filter in the registry's order and is written to hosts.json (plants rg1-per-host)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport @($noId | ForEach-Object { , (Get-RegionPart $_) }))
    Calls = @((Get-CallStack 'agentspace-host-agentspace'), (Get-CallDescribeAll @($i[0..2])), (Get-CallVolumesAll @($i[0..2])), (Get-CallSsmAll @($i[0..2])))
    Check = { param($run, $started) & $registryAfter $noId } } -Setup { Set-RegionHosts $noId $stackAnswer }
  $deniedStack = & $deniedOf 'DescribeStacks'
  Test-HostCase "${e}: 9b: a failed stack read costs that host alone: its failure line at its own place, the region's other hosts read and reported, 1 of 3 hosts failed, hosts.json unchanged (plants rg1-per-host, rg4-stop-region, rg11-stack-region)" @('status', '-All') @{
    Exit = 1
    Stderr = (Get-RegionReport @((Get-RegionPart $noId[0]), (Get-RegionFailure $noId[1] "agentspace: $deniedStack"), (Get-RegionPart $noId[2])) 1 3)
    Calls = @((Get-CallStack 'agentspace-host-agentspace'), (Get-CallDescribeAll @($i[0], $i[2])), (Get-CallVolumesAll @($i[0], $i[2])), (Get-CallSsmAll @($i[0], $i[2])))
    Check = { param($run, $started)
      $recs = @($noId | ForEach-Object { Get-RegionRecord $_ })
      if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-HostsBytes $recs))) { 'hosts.json was changed' } } } -Setup {
    Set-RegionHosts $noId @{ 'cloudformation describe-stacks agentspace-host-agentspace' = @(New-Step '' $deniedStack 254) }
  }
  $farNoId = @((New-RegionHost 'swimcoach' $i[0]), (New-RegionHost 'agentspace' $i[1] -R $east1 -NoId), (New-RegionHost 'bravo' $i[2]))
  Test-HostCase "${c}: 9c: a ready record of us-east-1 with no instance ID has its stack read in us-east-1, when the report reaches it, after us-east-2's calls (plants rg1-per-host, rg3-one-region)" @('status', '-All') @{
    Exit = 0; Stderr = (Get-RegionReport @($farNoId | ForEach-Object { , (Get-RegionPart $_) }))
    Calls = @(
      (Get-CallDescribeAll @($i[0], $i[2])), (Get-CallVolumesAll @($i[0], $i[2])), (Get-CallSsmAll @($i[0], $i[2])),
      (Get-CallStack 'agentspace-host-agentspace' $east1), (Get-CallDescribeAll @($i[1]) $east1), (Get-CallVolumesAll @($i[1]) $east1), (Get-CallSsmAll @($i[1]) $east1))
    Check = { param($run, $started) & $registryAfter $farNoId } } -Setup { Set-RegionHosts $farNoId $stackAnswer }
}
Exit-ConformanceRun
