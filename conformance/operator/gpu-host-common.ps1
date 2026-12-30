#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Shared code of the two GPU host files of this folder, test-gpu-host-type.ps1 and test-gpu-host-zone.ps1
# (E1.15-T01-S02, card #0545; D206 G4 to G6), and from #0574 their cases of a lease that asks for a class (D206 G4c).
# It dot-sources host-provision-common.ps1, and so helpers.ps1 and
# the harness, and reuses its stand-ins, its seeding and its runners. It starts no program of its own. Every
# function here has the prefix Gp.
#
# What it adds: a `windows/amd64` host record of the project `agentspace`, lease records that ask a GPU or a class, the
# answers of the two zone reads an update makes, and the checks of what a run or a `deploy` did.
#
# SAFETY. As host-provision-common.ps1: stand-ins for `aws`, `ssh` and `scp` alone, and every write under the
# throwaway home. Every ID is made up, built from parts so that no source line holds one whole. A failure reason
# never quotes the program's output, an ID or a path: it names what differs, the instance types and the counts.
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$script:GpStack = 'agentspace-windows-amd64-host-agentspace'
# The folder of the host's log and lock, the host's name (docs/operator.md, "A host's platform and its names").
$script:GpHostName = 'agentspace.windows-amd64'
$script:GpArgs = @('provision', '-Host', 'agentspace', '-Platform', 'windows/amd64')
$script:GpDeployArgs = @('deploy', '-Host', 'agentspace', '-Platform', 'windows/amd64')
# windows/amd64's sizes, smallest first, and the type each gives with no GPU and with each GPU model
# (docs/driver.md, "Sizes and instance types"; D206 G4, G4b; D249 W1, W2: a size under xl has no GPU type, and l has a
# type with no GPU, m8a.2xlarge, the smallest Windows host's). The one place these files restate them; a size added at the
# end is one more entry in each. GpSizes are the sizes with a GPU type.
$script:GpSizes = @('xl', '2xl', '4xl')
# With no class the type is the size's own minimum (D206 G4f), which at 2xl and 4xl is class c's; the first is l's.
$script:GpPlain = @('m8a.2xlarge', 'm8a.4xlarge', 'c8a.8xlarge', 'c8a.16xlarge')
$script:GpL4 = @('g6.4xlarge', 'g6.8xlarge', 'g6.16xlarge')
$script:GpL40s = @('g6e.4xlarge', 'g6e.8xlarge', 'g6e.16xlarge')
# Each class's type at each size that has one (D206 G4c, G4f). Class c has none at xl.
$script:GpClassC = [ordered]@{ '2xl' = 'c8a.8xlarge'; '4xl' = 'c8a.16xlarge' }
$script:GpClassM = [ordered]@{ 'l' = 'm8a.2xlarge'; 'xl' = 'm8a.4xlarge'; '2xl' = 'm8a.8xlarge'; '4xl' = 'm8a.16xlarge' }
$script:GpClassR = [ordered]@{ 'l' = 'r8a.2xlarge'; 'xl' = 'r8a.4xlarge'; '2xl' = 'r8a.8xlarge'; '4xl' = 'r8a.16xlarge' }
# The class types that no size has with no class, in the order a creation asks the zones about them, after $GpPlain.
$script:GpClassAlone = @('m8a.8xlarge', 'm8a.16xlarge') + @($script:GpClassR.Values)
# windows/amd64 types that the map held before D206 G4b and holds no more: a host of one meets no lease.
$script:GpUnmapped = @('m8a.large', 'm8a.xlarge', 'g6.xlarge', 'g6.2xlarge', 'g6e.xlarge', 'g6e.2xlarge')
$script:GpAll = @($script:GpPlain) + @($script:GpClassAlone) + @($script:GpL4) + @($script:GpL40s)

function New-GpId([string]$Prefix, [string]$Tail) { $Prefix + '-' + $Tail }
$script:GpVpc = New-GpId 'vpc' '0c0c0c0c0c0c0c0c2'
$script:GpSubnets = @{
  'us-east-2a' = (New-GpId 'subnet' '0d0d0d0d0d0d0d0a2'); 'us-east-2b' = (New-GpId 'subnet' '0d0d0d0d0d0d0d0b2')
  'us-east-2c' = (New-GpId 'subnet' '0d0d0d0d0d0d0d0c2')
}
$script:GpZones = @('us-east-2a', 'us-east-2b', 'us-east-2c')

# ---- The registry and the lease state file ----

# The host's record as text, its members in the order of the schema's table. -Region is written only when given,
# as a record of a host outside us-east-2 has it.
function New-GpRecord {
  param([string]$State = 'ready', [string]$Type = 'm8a.4xlarge', [string]$Region = '', [string]$Id = $script:HpHostId)
  $t = '{"project":"agentspace","platform":"windows/amd64",'
  if ($Region) { $t += '"region":"' + $Region + '",' }
  $t += '"stack":"' + $script:GpStack + '","state":"' + $State + '"'
  if ($State -ceq 'ready') { $t += ',"instance_id":"' + $Id + '","instance_type":"' + $Type + '"' }
  $t + ',"last_attempt_at":"2026-01-01T00:00:00Z"}'
}
# One lease record, its members in the order the program writes them, so that a record the program leaves as it
# was is the same text. -N is one hex digit, its place in the made-up IDs. -Gpu is `l4`, `l40s` or empty, and
# -Class `c`, `m`, `r` or empty; a lease has at most one of the two. -Memory is its memory_gib, 0 for none (#0608). A `ready` one expires far in the future and so
# holds the host.
function New-GpLease {
  param(
    [Parameter(Mandatory)][string]$N, [Parameter(Mandatory)][string]$Size, [string]$Gpu = '',
    [string]$Platform = 'windows/amd64', [string]$State = 'pending', [string]$Created = '2026-11-21T00:00:00Z',
    [string]$Project = 'agentspace', [string]$Class = '', [int]$Memory = 0
  )
  $id = ($N * 8) + '-4545-4545-8545-' + ($N * 12)
  $profile1 = if ($Platform -ceq 'windows/amd64') { 'agent-windows' } else { 'agent-linux' }
  $r = [ordered]@{ id = $id; project = $Project; state = $State; platform = $Platform; profile = $profile1; size = $Size }
  if ($Gpu) { $r['gpu'] = $Gpu }
  if ($Class) { $r['class'] = $Class }
  if ($Memory -gt 0) { $r['memory_gib'] = $Memory }
  $r['ttl_seconds'] = 3600
  $r['created_at'] = $Created
  if ($State -ceq 'ready') { $r['expires_at'] = '2099-01-01T00:00:00Z' }
  if ($State -ceq 'released') { $r['released_at'] = '2026-11-21T00:10:00Z' }
  if ($State -ceq 'ready') { $r['ssh'] = [ordered]@{ host_alias = ('agentspace-{0}-{1}' -f $Project, $id.Substring(0, 8)); user = 'agent' } }
  $r['driver'] = 'ec2'
  $r
}
# A lease record as the compact text the file holds.
function Get-GpText($Lease) { ConvertTo-Json -InputObject $Lease -Compress -Depth 8 }

# ---- The answers ----

# `$Offered`: zone -> the types it offers.
function New-GpOfferings([System.Collections.IDictionary]$Offered) {
  $items = @(foreach ($z in $Offered.Keys) { foreach ($t in $Offered[$z]) { [ordered]@{ InstanceType = $t; LocationType = 'availability-zone'; Location = $z } } })
  New-HpStep (ConvertTo-Json -Compress -Depth 6 -InputObject ([ordered]@{ InstanceTypeOfferings = $items }))
}
# Every zone named offers every type, but those of `$Lacks`, zone -> the types it lacks.
function New-GpOfferingsBut([System.Collections.IDictionary]$Lacks = @{}, [string[]]$Zones = $script:GpZones) {
  $o = [ordered]@{}
  foreach ($z in $Zones) { $o[$z] = @($script:GpAll | Where-Object { -not ($Lacks.Contains($z) -and $Lacks[$z] -ccontains $_) }) }
  New-GpOfferings $o
}
# The answer of the host's own instance read: one instance in the zone named, or no reservation for ''.
function New-GpWhere([string]$Zone) {
  $res = @()
  if ($Zone) { $res = @(@{ Instances = @(@{ Placement = @{ AvailabilityZone = $Zone } }) }) }
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ Reservations = $res }))
}
# The count of the hosts in each zone, for a creation: `$Counts`, zone -> number.
function New-GpCount([System.Collections.IDictionary]$Counts = @{}) {
  $res = @(foreach ($z in $Counts.Keys) {
      if ($Counts[$z] -gt 0) { [ordered]@{ Instances = @(1..$Counts[$z] | ForEach-Object { [ordered]@{ Placement = [ordered]@{ AvailabilityZone = $z } } }) } }
    })
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ Reservations = $res }))
}
# A deploy that AWS refuses, which ends a run or a `deploy` right after the call whose parameters a case reads.
function New-GpRefusedDeploy { New-HpStep '' 'A made-up refusal of this deploy.' 255 }
# The AWS answers for a host whose stack exists. The deploy is refused unless -Deploy gives another step.
function Get-GpExisting {
  param([string]$Type = 'm8a.4xlarge', $Offerings = (New-GpOfferingsBut), $Where = (New-GpWhere 'us-east-2a'), $Deploy = (New-GpRefusedDeploy))
  @{
    'cloudformation describe-stacks' = @((New-HpStack $script:GpStack 'UPDATE_COMPLETE' $script:HpHostId $Type))
    'ec2 describe-instances' = @($Where)
    'ec2 describe-instance-type-offerings' = @($Offerings)
    'cloudformation deploy' = @($Deploy)
  }
}
# The AWS answers for a host whose stack does not exist.
function Get-GpCreating {
  param($Offerings = (New-GpOfferingsBut), [System.Collections.IDictionary]$Counts = @{}, $Deploy = (New-GpRefusedDeploy))
  @{
    'cloudformation describe-stacks' = @((New-HpNoStack $script:GpStack))
    'ec2 describe-instance-type-offerings' = @($Offerings)
    'ec2 describe-instances' = @((New-GpCount $Counts))
    'cloudformation deploy' = @($Deploy)
  }
}

# ---- Seeding and running ----

# regions.json with one network, for us-east-2, over the three zones; current us-east-2.
function Set-GpRegions($H) {
  $subnets = @(foreach ($z in $script:GpZones) { [ordered]@{ zone = $z; subnet = $script:GpSubnets[$z] } })
  $doc = [ordered]@{ version = 0; current = 'us-east-2'; networks = @([ordered]@{ region = 'us-east-2'; vpc = $script:GpVpc; subnets = $subnets }) }
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace/regions.json') -Text ((ConvertTo-Json -Compress -Depth 8 -InputObject $doc) + "`n")
}
# The home of one case: the host's record beside swimcoach's, the leases, and the scenario.
function Initialize-Gp {
  param($H, $S, [string]$Record, $Leases = @(), [hashtable]$Aws, [array]$Rules = @())
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($Record))
  Write-HpFile -H $H -Path (Get-HpLeasesFile $H) -Text ('{"version":0,"leases":[' + ((@($Leases) | ForEach-Object { Get-GpText $_ }) -join ',') + ']}' + "`n")
  Set-HpScenario -H $H -S $S -LockProject $script:GpHostName -Scenario @{ aws = $Aws; rules = $Rules }
}

# ---- What a run did ----

# Each aws call's arguments joined by spaces, and every other call as its kind.
function Get-GpCallTexts($Calls) { @($Calls | ForEach-Object { if ($_['kind'] -eq 'aws') { @($_['a']) -join ' ' } else { [string]$_['kind'] } }) }
# The calls' names, `<service> <operation>` or the kind, for a failure's reason: no argument is quoted.
function Get-GpNames($Calls) { (@($Calls | ForEach-Object { Get-HpCallName $_ }) -replace '^aws ', '') -join ', ' }
function Get-GpCallStack([string]$Region = 'us-east-2') { "cloudformation describe-stacks --region $Region --output json --stack-name $($script:GpStack)" }
function Get-GpCallWhere([string]$Region = 'us-east-2') {
  "ec2 describe-instances --region $Region --output json --filters Name=tag:project,Values=$($script:GpStack) Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped"
}
# The read of the host's own instance that a provisioning run makes before the deploy of a stack that is there (D252 A6).
function Get-GpCallLook([string]$Region = 'us-east-2') { Get-HpLookArguments $script:HpHostId $Region }
function Get-GpCallOfferings([string[]]$Types, [string]$Region = 'us-east-2') {
  "ec2 describe-instance-type-offerings --region $Region --output json --location-type availability-zone --filters Name=instance-type,Values=$($Types -join ',')"
}
function Get-GpCallCount([string]$Region = 'us-east-2') {
  "ec2 describe-instances --region $Region --output json --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped"
}
# The zone reads of an update or a creation among the calls: the offerings read, and an instance read by tag.
function Get-GpZoneReads($Calls) {
  @($Calls | Where-Object { $_['kind'] -eq 'aws' -and ($_['a'][1] -ceq 'describe-instance-type-offerings' -or ($_['a'][1] -ceq 'describe-instances' -and (@($_['a']) -join ' ').Contains('Name=tag:project'))) })
}
# The `--parameter-overrides` of each `cloudformation deploy`, one list per call.
function Get-GpOverrides($Calls) {
  @($Calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'cloudformation' -and $_['a'][1] -ceq 'deploy' } | ForEach-Object {
      $a = @($_['a'])
      $i = [array]::IndexOf($a, '--parameter-overrides')
      , @(if ($i -ge 0) { $a[($i + 1)..($a.Count - 1)] })
    })
}
# The problems of the one deploy's InstanceType: $Want, or no override at all for ''. -Alone says the deploy is
# an update, whose one override is the type.
function Add-GpTypeProblem {
  param($Problems, $Calls, [AllowEmptyString()][string]$Want, [switch]$Creating)
  $all = @(Get-GpOverrides $Calls)
  if ($all.Count -ne 1) { $Problems.Add("There were $($all.Count) cloudformation deploy calls, not one; the calls: $(Get-GpNames $Calls)"); return }
  $over = @($all[0])
  $types = @($over | Where-Object { $_ -clike 'InstanceType=*' })
  $shown = if ($types.Count -eq 1 -and $types[0] -cmatch '\AInstanceType=[a-z0-9.-]+\z') { $types[0] } else { "$($types.Count) InstanceType parameters" }
  if ($Want) {
    if ($types.Count -ne 1 -or $types[0] -cne "InstanceType=$Want") { $Problems.Add("cloudformation deploy was given $shown, not InstanceType=$Want") }
    elseif (-not $Creating -and $over.Count -ne 1) { $Problems.Add("The update passes $($over.Count) parameters, not InstanceType alone") }
  } elseif ($over.Count -ne 0) { $Problems.Add("cloudformation deploy was given $($over.Count) parameters ($shown), though no type is to be passed") }
}

# ---- What a run left ----

function Get-GpLease($H, [string]$Id) {
  $all = Read-HpLeases $H
  if ($null -eq $all) { return $null }
  foreach ($r in $all) { if ($r['id'] -ceq $Id) { return $r } }
  $null
}
# A record or a list as one comparable text: keys sorted, values as JSON.
function Format-GpCanon($V) {
  if ($null -eq $V) { return 'null' }
  if ($V -is [System.Collections.IDictionary]) { return '{' + ((@($V.Keys | Sort-Object { [string]$_ } -CaseSensitive) | ForEach-Object { "`"$_`":" + (Format-GpCanon $V[$_]) }) -join ',') + '}' }
  if ($V -is [System.Collections.IEnumerable] -and $V -isnot [string]) { return '[' + ((@($V) | ForEach-Object { Format-GpCanon $_ }) -join ',') + ']' }
  ConvertTo-Json -InputObject $V -Compress
}
# Problems: the lease is not `unsatisfiable` with exactly one `no_capacity` reason whose message is $Message, or a
# member besides `state` and `reasons` changed.
function Add-GpRefusedProblem {
  param($Problems, $H, $Seed, [string]$Message, [string]$What)
  $r = Get-GpLease $H $Seed['id']
  if ($null -eq $r) { $Problems.Add("$What is gone from the lease state file"); return }
  if ($r['state'] -cne 'unsatisfiable') { $Problems.Add("$What is '$($r['state'])', not unsatisfiable"); return }
  $reasons = @(if ($r.ContainsKey('reasons')) { $r['reasons'] })
  if ($reasons.Count -ne 1) { $Problems.Add("$What has $($reasons.Count) reasons, not one") }
  else {
    if (@($reasons[0].Keys).Count -ne 2 -or $reasons[0]['code'] -cne 'no_capacity') { $Problems.Add("$What's reason is not a code no_capacity and a message alone") }
    if ($reasons[0]['message'] -cne $Message) { $Problems.Add("$What's reason is not the message: $Message") }
  }
  $keys = @(@($r.Keys) + @($Seed.Keys) | Sort-Object -Unique | Where-Object { $_ -cnotin 'state', 'reasons' })
  $changed = @($keys | Where-Object { -not $r.ContainsKey($_) -or -not $Seed.Contains($_) -or (Format-GpCanon $r[$_]) -cne (Format-GpCanon $Seed[$_]) })
  if ($changed.Count -gt 0) { $Problems.Add("$What has members besides state and reasons changed: $($changed -join ' ')") }
}
# Problems: the file does not hold the lease's record as the very text it was seeded with.
function Add-GpUnchangedProblem {
  param($Problems, $H, $Seed, [string]$What)
  $f = Get-HpLeasesFile $H
  $text = if (Test-Path -LiteralPath $f -PathType Leaf) { [IO.File]::ReadAllText($f) } else { '' }
  if (-not $text.Contains((Get-GpText $Seed))) {
    $now = Get-GpLease $H $Seed['id']
    $state = if ($null -eq $now) { 'gone' } else { $now['state'] }
    $Problems.Add("$What is not left as it was, byte for byte (it is $state)")
  }
}
# The lease IDs the run's log says it refused, in the log's order.
function Get-GpRefusedLines($Log) { @($Log.Lines | Where-Object { $_.Ok -and $_.Step -ceq 'place' -and $_.Outcome -ceq 'refused' } | ForEach-Object { $_.Rest -replace '^ lease=', '' }) }
