#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the zone a stack `deploy` creates goes in (docs/operator.md, "deploy" steps 2 and 4 for
# a stack it creates, "Where a new host goes", "Calls by command", "Messages"; docs/state.md, "The host registry"
# and "The regions file"; D183 R1, R2, R7 and Z1 to Z4, D184 L3 and L4). Card #0495 (E1.11-T01-S03), the cases of
# its "Done when": the zone with the fewest agentspace hosts that offers the platform's whole size ladder, the
# fall-back to the zones that offer the size asked, no stack when none does, today's behaviour with no network
# listed for us-east-2, the refusal of another region with no network, the host record's `region`, the calls an
# update makes, a `regions.json` that cannot be read, and the malformed or failed answer of each new read.
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh` and `scp` that log every
# call and answer from files beside them (conformance/operator/host-commands-common.ps1), a made-up public key,
# the home's throwaway CA, a stack parameters file the fixture writes, and a regions.json the case writes. Every
# case ends `deploy` at step 5 or before it, with a stack that has no InstanceId output, so that `sync` never
# runs and neither ssh nor scp is started.
#
# The calls of a creation are checked exactly, as a list, in the order the spec fixes (operator.md, "Where a new
# host goes", and "Calls by command"). With a network listed for the current region:
#   1. `cloudformation describe-stacks`, the existence check, in the RECORD's region (us-east-2 for a record with
#      none); the current region is read from regions.json right after it, with no call.
#   2. `ec2 describe-instance-type-offerings --location-type availability-zone --filters
#      Name=instance-type,Values=<the ladder's types, comma-joined, then the size asked when it is not one of
#      them>`, in the current region.
#   3. `ec2 describe-instances --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-*
#      Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped`, only when a zone is a
#      candidate.
#   4. `ssm get-parameter`, the image, after the CA check, which makes no call.
#   5. `cloudformation describe-stacks` of agentspace-shared, in the current region (#0646).
#   6. `cloudformation deploy`, with the zone's subnet and the network's VPC as `SubnetId=` and `VpcId=`.
#   7. `cloudformation describe-stacks`, step 5's read, in the current region.
# With no network listed for us-east-2 the calls are 1, 4, 5, 6 and 7, with the file's pair. A stack that exists is
# updated with calls 1, 6 and 7 alone, all in the record's region.
#
# The messages are the spec's, exactly: the no-zone message and the no-network refusal of operator.md, "Where a
# new host goes", and each malformed answer of the two new reads as zone.rs words them.
#
# Pinned by other stories, each in ONE place so that a change is one edit:
# - regions.json's form is story S02's (#0494): Set-RegionsFile writes it, in the pinned shape
#   `{ version, current, networks: [ { region, vpc, subnets: [ { zone, subnet } ] } ] }`.
# - The record's `region` member is story S01's (#0493): `region`, after `platform`, omitted for us-east-2 (D183
#   R1). A case that needs a record with it, New-RegionRecord, fails on a build whose hosts schema lacks the
#   member; the cases that read it, with Get-RecordMember, say so.
#
# Cases: 1 to 4 the zone choice (Z1, Z2); 5 no zone at all; 6 no network listed for us-east-2 (Z3); 7 another
# region with no network (R7); 8 the record's region (R1, R7); 9 an update (Z4); 10 each new read's malformed
# answer and failure; 11 every call of a creation carries its region (R2, R7); 12 a linux/amd64 ladder; 13 a size
# asked that is not in the ladder; 14 an update names the record's region and reads no regions.json (R2); 15 a
# regions.json that cannot be read.
#
# Each result's name ends in `(plants zn<k>-<name>, ...)`, naming each plant of
# conformance/operator/plants/patches/zn<k>.patch that it MUST fail under, or in `(no plant: <why>)`.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. The key is made up, and so is every ID, built from
# parts so that no source line holds one whole. No real hosts.json, regions.json or stack-parameters.json is
# read or written: each is the throwaway home's own. A failure reason never quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-deploy-zone.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'
$signIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$templatePattern = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace\.yaml$'

# ---- The spec's messages, exactly (operator.md, "Where a new host goes") ----
# A deploy with no zone to use (case 5): the current region and the size asked.
$passedType = 'm9g.2xlarge'
$noZoneMessage = "agentspace: No zone of region 'us-east-2' offers instance type '$passedType'; no stack was made."
# A current region with no network listed (case 7), for every region but us-east-2.
$noNetworkMessage = "agentspace: Region 'us-east-1' has no network; run 'agentspace-operator network -Region us-east-1' first."
# The prefixes of each new read's malformed answer (case 10); the member is the path operator.md writes.
$unexpectedOfferings = 'agentspace: Unexpected answer from ec2 describe-instance-type-offerings: no '
$unexpectedHosts = 'agentspace: Unexpected answer from ec2 describe-instances: no '

# ---- Made-up identifiers, in AWS's shapes, built from parts so that no line holds one whole ----
function New-FakeId([string]$Prefix, [string]$Tail) { $Prefix + '-' + $Tail }
$vpcEast2 = New-FakeId 'vpc' '0a0a0a0a0a0a0a0a2'
$vpcEast1 = New-FakeId 'vpc' '0a0a0a0a0a0a0a0a1'
$zoneSubnets = @{
  'us-east-2a' = (New-FakeId 'subnet' '0b0b0b0b0b0b0b0a2'); 'us-east-2b' = (New-FakeId 'subnet' '0b0b0b0b0b0b0b0b2')
  'us-east-2c' = (New-FakeId 'subnet' '0b0b0b0b0b0b0b0c2')
  'us-east-1a' = (New-FakeId 'subnet' '0b0b0b0b0b0b0b0a1'); 'us-east-1b' = (New-FakeId 'subnet' '0b0b0b0b0b0b0b0b1')
  'us-east-1c' = (New-FakeId 'subnet' '0b0b0b0b0b0b0b0c1')
}

# ---- The platforms' ladders (the story's pin P5; D217 M1, M2) ----
# A platform's column, its C types, and then every type with more memory than a plain size's, its M types and its R
# types, each once. The one place this file restates them; only the two Linux platforms are used here.
function New-ZoneTypes([string]$Family) { @('large', 'xlarge', '2xlarge', '4xlarge', '8xlarge', '16xlarge' | ForEach-Object { "$Family.$_" }) }
$columns = @{ 'linux/arm64' = (New-ZoneTypes 'c9g'); 'linux/amd64' = (New-ZoneTypes 'c8a') }
$ladders = @{
  'linux/arm64' = @($columns['linux/arm64']) + @(New-ZoneTypes 'm9g') + @(New-ZoneTypes 'r9g')
  'linux/amd64' = @($columns['linux/amd64']) + @(New-ZoneTypes 'm8a') + @(New-ZoneTypes 'r8a')
}
# The types the offerings read asks for: the platform's ladder, then the size asked when it is not in it.
function Get-LadderTypes([string]$Platform = 'linux/arm64', [string]$Passed = '') {
  $t = @($ladders[$Platform])
  if ($Passed -and $t -cnotcontains $Passed) { $t += $Passed }
  , $t
}

# ---- regions.json ----
# The file's form is story S02's (#0494): this one helper writes it, in the pinned shape (`version` first as
# stack-parameters.json's form has it, then `current` and `networks`, each network its `region`, `vpc` and
# `subnets` of `zone` and `subnet`). A change to the form is a change here.
# $Networks is a list of hashtables @{ Region; Vpc; Subnets = <ordered zone -> subnet> }.
function Set-RegionsFile {
  param([string]$Current = 'us-east-2', [object[]]$Networks = @())
  $nets = @(foreach ($n in $Networks) {
      [ordered]@{
        region = $n.Region; vpc = $n.Vpc
        subnets = @(foreach ($z in $n.Subnets.Keys) { [ordered]@{ zone = $z; subnet = $n.Subnets[$z] } })
      }
    })
  $text = ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ version = 0; current = $Current; networks = $nets })
  Set-RegionsText ($text + "`n")
}
function Set-RegionsText([string]$Text) {
  $path = Join-Path $script:Fx.Agentspace 'regions.json'
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $path), $Text)
}
function Remove-RegionsFile { Remove-HomePath (Join-Path $script:Fx.Agentspace 'regions.json') }
# A network of $Region over the zones named, in the order given, with the made-up subnets above.
function New-ZoneNetwork([string]$Region, [string]$Vpc, [string[]]$Zones) {
  $s = [ordered]@{}
  foreach ($z in $Zones) { $s[$z] = $zoneSubnets[$z] }
  @{ Region = $Region; Vpc = $Vpc; Subnets = $s }
}

# ---- The host registry's record with a region, story S01's member (#0493), after `platform` and before `stack` ----
function New-RegionRecord([string]$Region, [string]$Project = 'agentspace', [string]$State = 'creating', [string]$LastAttempt = '2026-01-01T00:00:00Z') {
  (New-HostRecord -Project $Project -State $State -LastAttempt $LastAttempt) -creplace '"stack":', ('"region":"' + $Region + '","stack":')
}

# ---- The answers of the two new reads, in the JSON the AWS CLI prints ----
# $Offered: zone -> the types it offers (a type a zone lacks is absent). $Counts: zone -> the agentspace hosts in it.
function New-OfferingsDoc([System.Collections.IDictionary]$Offered) {
  $items = @(foreach ($z in $Offered.Keys) { foreach ($t in $Offered[$z]) { [ordered]@{ InstanceType = $t; LocationType = 'availability-zone'; Location = $z } } })
  ConvertTo-Json -Compress -Depth 6 -InputObject ([ordered]@{ InstanceTypeOfferings = $items })
}
function New-ZoneHostsDoc([System.Collections.IDictionary]$Counts) {
  $res = @(foreach ($z in $Counts.Keys) {
      if ($Counts[$z] -gt 0) {
        [ordered]@{ Instances = @(1..$Counts[$z] | ForEach-Object { [ordered]@{ Placement = [ordered]@{ AvailabilityZone = $z } } }) }
      }
    })
  ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ Reservations = $res })
}
# The stand-in's answers to the two reads. The offerings call is keyed by its operation alone; the hosts read by
# `ec2 describe-instances` alone, which every call that names an instance ID matches first by its own key.
function Get-ZoneAnswers([System.Collections.IDictionary]$Offered, [System.Collections.IDictionary]$Counts) {
  @{
    'ec2 describe-instance-type-offerings' = @(New-Step (New-OfferingsDoc $Offered))
    'ec2 describe-instances' = @(New-Step (New-ZoneHostsDoc $Counts))
  }
}

# ---- The calls, as the spec writes them, each for a region ----
function Get-ZoneCallStack([string]$Stack, [string]$Region) { "cloudformation describe-stacks --region $Region --output json --stack-name $Stack" }
function Get-ZoneCallOfferings([string]$Region, [string[]]$Types) {
  "ec2 describe-instance-type-offerings --region $Region --output json --location-type availability-zone --filters Name=instance-type,Values=$($Types -join ',')"
}
function Get-ZoneCallHosts([string]$Region) {
  "ec2 describe-instances --region $Region --output json --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped"
}
function Get-ZoneCallImage([string]$Region, [string]$Parameter) { "ssm get-parameter --region $Region --output json --name $Parameter" }
function Get-ZoneDeployCall([string]$Stack, [string]$Region, [string[]]$Overrides = @()) {
  $a = @('cloudformation', 'deploy', '--region', $Region, '--stack-name', $Stack, '--template-file', $templatePattern,
    '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', "project=$Stack")
  if ($Overrides.Count -gt 0) { $a += '--parameter-overrides'; $a += $Overrides }
  , $a
}

# The calls of one operation, by the start of their arguments joined by single spaces.
function Get-MadeCalls([string]$Prefix) { @(Get-AwsCalls | Where-Object { $_.Text -like "$Prefix*" }) }

# Every call of the five kinds that carry a region by spec (R2, R7) holds `--region <wanted>` exactly once. The
# existence check, the first `describe-stacks`, names $Record, the record's region (us-east-2 for a record with
# none); every other call of the five names $Current. A problem names the call's operation and never a value.
function Get-ZoneRegionProblems([string]$Current, [string]$Record = 'us-east-2') {
  $p = [System.Collections.Generic.List[string]]::new()
  $stacks = 0
  foreach ($c in Get-AwsCalls) {
    $op = if ($c.a.Count -ge 2) { $c.a[0] + ' ' + $c.a[1] } else { '' }
    $isHosts = $op -ceq 'ec2 describe-instances' -and $c.Text.Contains('Name=tag:project')
    $want = $null
    if ($op -ceq 'cloudformation describe-stacks') { $want = if ($stacks -eq 0) { $Record } else { $Current }; $stacks++ }
    elseif ($op -ceq 'ec2 describe-instance-type-offerings' -or $op -ceq 'ssm get-parameter' -or $op -ceq 'cloudformation deploy' -or $isHosts) { $want = $Current }
    else { continue }
    $i = [array]::IndexOf($c.a, '--region')
    if ($i -lt 0 -or $i + 1 -ge $c.a.Count -or $c.a[$i + 1] -cne $want) { $p.Add("The $op call does not carry the region the spec gives it") }
    if (@($c.a | Where-Object { $_ -ceq '--region' }).Count -ne 1) { $p.Add("The $op call does not carry --region exactly once") }
  }
  $p.ToArray()
}

Invoke-HostFile -FileName 'test-unmet-host-deploy-zone.ps1' -Body {
  param($fx)
  $idNew = $script:IdNew
  $stack = 'agentspace-host-agentspace'
  $ca = ([IO.File]::ReadAllText((Join-Path $fx.CaDir 'agentspace_ca.pub')).Trim() -split '\s+')[0..1] -join ' '
  $key = $fx.PubKey
  $image = $script:StandInImage
  $armParameter = $script:ArmImageParameter
  # linux/amd64's public parameter is linux/arm64's with the architecture changed (operator.md, deploy, step 3).
  $amdParameter = $armParameter -creplace '/arm64/', '/amd64/'
  $d = 'operator.md#deploy'
  $arm = Get-LadderTypes 'linux/arm64'
  $net2 = New-ZoneNetwork 'us-east-2' $vpcEast2 @('us-east-2a', 'us-east-2b', 'us-east-2c')
  $net1 = New-ZoneNetwork 'us-east-1' $vpcEast1 @('us-east-1a', 'us-east-1b', 'us-east-1c')
  $noOutput = New-Step (New-StackDoc -StackName $stack)
  $noInstanceId = "agentspace: Stack '$stack' has no InstanceId output."
  $absent = New-Step '' "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $stack does not exist" 254
  $rec = @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -State 'creating' -LastAttempt '2026-01-01T00:00:00Z'))
  $recBytes = Get-HostsBytes $rec
  # What a deploy that stops before cloudformation deploy leaves: the record as written. A record that holds no
  # instance_type, full_run_at or fingerprint has nothing for step 4 to remove, so the file is not written at all.
  $registryIsAsWritten = { if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $recBytes)) { 'hosts.json was changed' } }
  $createdOk = @($noInstanceId)

  # The new stack's creation parameters with the zone's subnet and the network's VPC (or the file's) in the file's places.
  function Get-ZoneOverrides([string]$ForStack, [string]$Subnet, [string]$Vpc, [string]$ImageId, [string[]]$Tail = @()) {
    @("SshPublicKey=$key", "SubnetId=$Subnet", "VpcId=$Vpc", "HostName=$ForStack", "CaPublicKey=$ca", "ImageId=$ImageId") + $Tail
  }
  # The calls of a creation that makes both zone reads and goes on to deploy, in the order the spec fixes: the existence
  # check in the record's region, the offerings, the count, the image, the deploy and step 5's read, each in the current one.
  function Get-ZoneRun {
    param([string]$ForStack = $stack, [string]$Region = 'us-east-2', [string]$RecordRegion = 'us-east-2', [string[]]$Types = $arm, [Parameter(Mandatory)][string]$Zone, [string[]]$Tail = @(), [string]$Parameter = $armParameter, $Network = $null)
    $n = if ($null -ne $Network) { $Network } elseif ($Region -ceq 'us-east-2') { $net2 } else { $net1 }
    @((Get-ZoneCallStack $ForStack $RecordRegion), (Get-ZoneCallOfferings $Region $Types), (Get-ZoneCallHosts $Region), (Get-ZoneCallImage $Region $Parameter), (Get-CallShared $Region),
      (Get-ZoneDeployCall $ForStack $Region (Get-ZoneOverrides $ForStack $n.Subnets[$Zone] $n.Vpc $image $Tail)), (Get-ZoneCallStack $ForStack $Region))
  }
  # A host whose record exists and whose stack is answered by $Steps (existence check, then step 5), with the zone reads' answers.
  function Set-ZoneStack($Steps, [hashtable]$More = @{}, [string]$ForStack = $stack, [string[]]$Records = $rec) {
    Set-HostsRecords $Records
    Set-AwsScenario (Merge-Scenario @{ "cloudformation describe-stacks $ForStack" = @($Steps) } $More)
  }
  # Every case starts with no regions.json: Reset-HostCase leaves it, and a case that wants one writes it.
  function Test-ZoneCase([string]$ZName, [string[]]$ZArguments, [hashtable]$ZExpect, [scriptblock]$ZSetup) {
    $zCaseSetup = $ZSetup
    $zWrapped = { Remove-RegionsFile; & $zCaseSetup }
    Test-HostCase $ZName $ZArguments $ZExpect -Setup $zWrapped
  }
  # A success of the zone reads, as every case that goes on to deploy sees it.
  $allOffer2 = [ordered]@{ 'us-east-2a' = $arm; 'us-east-2b' = $arm; 'us-east-2c' = $arm }
  $allOffer1 = [ordered]@{ 'us-east-1a' = $arm; 'us-east-1b' = $arm; 'us-east-1c' = $arm }
  $deploying2 = "Deploying stack '$stack' in us-east-2..."
  $deploying1 = "Deploying stack '$stack' in us-east-1..."

  # ============ Case 1 to 4: the zone choice (Z1, Z2) ============
  # Case 1: six hosts in 2a and none elsewhere places the new host in 2b, the first of the two zones with none.
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 Z1: six hosts in us-east-2a and none elsewhere, every zone offering the whole ladder: the new stack takes us-east-2b's subnet and the network's VPC, after one offerings read and one hosts read (plants zn1-fewest-most, zn2-tie-last)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = @($deploying2, $noInstanceId); Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # Case 2: a tie goes to the first zone by name, among the fewest. The network, the offerings and the hosts are
  # listed out of name order, so a first-listed zone is not taken for the first by name.
  $netCba = New-ZoneNetwork 'us-east-2' $vpcEast2 @('us-east-2c', 'us-east-2b', 'us-east-2a')
  $offerCab = [ordered]@{ 'us-east-2c' = $arm; 'us-east-2a' = $arm; 'us-east-2b' = $arm }
  $zRun = Get-ZoneRun -Zone 'us-east-2a'
  Test-ZoneCase "${d}: D183 Z1: a tie, one host in each of us-east-2a, us-east-2b and us-east-2c, goes to the first zone by name, us-east-2a, whatever order the network and the answers list the zones in (plant zn2-tie-last)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $offerCab ([ordered]@{ 'us-east-2c' = 1; 'us-east-2a' = 1; 'us-east-2b' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($netCba)
  }
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 Z1: a tie among the fewest, us-east-2b and us-east-2c with one host each and us-east-2a with two, goes to the first of those two by name, us-east-2b (plants zn1-fewest-most, zn2-tie-last)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $offerCab ([ordered]@{ 'us-east-2c' = 1; 'us-east-2a' = 2; 'us-east-2b' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($netCba)
  }
  $zRun = Get-ZoneRun -Zone 'us-east-2a'
  Test-ZoneCase "${d}: D183 Z1: no agentspace host in the region at all, which the hosts read answers with an empty list, goes to the first zone by name, us-east-2a (plant zn2-tie-last)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $offerCab ([ordered]@{}))
    Set-RegionsFile -Current 'us-east-2' -Networks @($netCba)
  }
  # Case 3: a zone that lacks one ladder type is passed over though it holds the fewest hosts (Z2).
  $lacks2xl = @($arm | Where-Object { $_ -cne 'c9g.8xlarge' })
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 Z2: us-east-2a, which has no host but lacks only c9g.8xlarge, the type of 2xl (D193 X5), is passed over for us-east-2b, which has one host and the whole ladder (plants zn1-fewest-most, zn3-no-ladder)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers ([ordered]@{ 'us-east-2a' = $lacks2xl; 'us-east-2b' = $arm; 'us-east-2c' = $arm }) ([ordered]@{ 'us-east-2b' = 1; 'us-east-2c' = 2 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # The same for 4xl's type (D206 G4d): a zone that lacks only c9g.16xlarge is passed over.
  $lacks4xl = @($arm | Where-Object { $_ -cne 'c9g.16xlarge' })
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 Z2: us-east-2a, which has no host but lacks only c9g.16xlarge, the type of 4xl (D206 G4d), is passed over for us-east-2b, which has one host and the whole ladder (plants xt2-arm64-zone-need-not-offer-4xl, zn1-fewest-most, zn3-no-ladder)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers ([ordered]@{ 'us-east-2a' = $lacks4xl; 'us-east-2b' = $arm; 'us-east-2c' = $arm }) ([ordered]@{ 'us-east-2b' = 1; 'us-east-2c' = 2 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # D217 M2 (#0608): the types with more memory are asked about too, so a zone that lacks one alone is passed over.
  $lacksR = @($arm | Where-Object { $_ -cne 'r9g.16xlarge' })
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D217 M2: us-east-2a, which has no host but lacks only r9g.16xlarge, is passed over for us-east-2b, which has one host and the whole ladder (plant mm5-ladder-column-only)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers ([ordered]@{ 'us-east-2a' = $lacksR; 'us-east-2b' = $arm; 'us-east-2c' = $arm }) ([ordered]@{ 'us-east-2b' = 1; 'us-east-2c' = 2 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # With no zone that has every type, the zones with the column and the size asked come next (D206 G4e on every platform).
  $noR = @($arm | Where-Object { $_ -cne 'r9g.large' })
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D217 M2: with r9g.large offered nowhere, the zones that offer the column are the candidates: us-east-2b, past us-east-2a, which has no host and lacks c9g.4xlarge too (plant mm5-ladder-column-only)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers ([ordered]@{ 'us-east-2a' = @($noR | Where-Object { $_ -cne 'c9g.4xlarge' }); 'us-east-2b' = $noR; 'us-east-2c' = $noR }) ([ordered]@{ 'us-east-2b' = 1; 'us-east-2c' = 2 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # A zone that offers the whole ladder but has no subnet in the region's network is not a candidate (Z3). The network
  # lists us-east-2a alone, which holds three hosts, while us-east-2b, with none, and us-east-2c offer the whole ladder
  # and have no subnet: a zone chosen by its count and not by its place in the network would be us-east-2b. With one
  # candidate, no choice among candidates changes the result.
  $netA = New-ZoneNetwork 'us-east-2' $vpcEast2 @('us-east-2a')
  $zRun = Get-ZoneRun -Zone 'us-east-2a' -Network $netA
  Test-ZoneCase "${d}: D183 Z3: us-east-2b and us-east-2c offer the whole ladder, and us-east-2b holds no host, but neither has a subnet in the network, which lists us-east-2a alone: the stack takes us-east-2a's subnet (no plant: the candidates are made from the network's own subnets, so no one edit puts a zone with none among them)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 3 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($netA)
  }
  # Case 4: no zone offers the whole ladder or the whole column, so the candidates are the zones that offer the size
  # asked, and the fewest hosts among those wins, though a zone that does not offer it has fewer still.
  $zRun = Get-ZoneRun -Zone 'us-east-2c' -Types (Get-LadderTypes 'linux/arm64' $passedType) -Tail @("InstanceType=$passedType")
  $zOffered = [ordered]@{
    'us-east-2a' = @($arm | Where-Object { $_ -cne $passedType })
    'us-east-2b' = @($arm | Where-Object { $_ -cne 'c9g.large' })
    'us-east-2c' = @($arm | Where-Object { $_ -cne 'c9g.4xlarge' })
  }
  Test-ZoneCase "${d}: D183 Z2: with no zone offering the whole ladder or the column, the candidates are the zones that offer the size asked, ${passedType}: us-east-2c, with one host, wins over us-east-2b with three and over us-east-2a, which has none but lacks the type (plants zn1-fewest-most, zn4-no-fallback)" @('deploy', '-Host', 'agentspace', '-InstanceType', $passedType) @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $zOffered ([ordered]@{ 'us-east-2b' = 3; 'us-east-2c' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }

  # ============ Case 5: no zone offers even the size asked ============
  # Exit 1, the existence check and the offerings read and no other call: no hosts read, no image read, no
  # `cloudformation deploy`, and hosts.json as written: the record holds no instance_type, full_run_at or fingerprint,
  # so step 4 has nothing to remove, and no step before it writes the registry.
  $zRun = @((Get-ZoneCallStack $stack 'us-east-2'), (Get-ZoneCallOfferings 'us-east-2' (Get-LadderTypes 'linux/arm64' $passedType)))
  foreach ($case in @(
      @('every zone offers the ladder but not the size asked', [ordered]@{ 'us-east-2a' = @($arm | Where-Object { $_ -cne $passedType }); 'us-east-2b' = @($arm | Where-Object { $_ -cne $passedType }); 'us-east-2c' = @($arm | Where-Object { $_ -cne $passedType }) }),
      @('the offerings read answers with no zone at all', [ordered]@{})
    )) {
    $zWhy = $case[0]; $zOff = $case[1]
    Test-ZoneCase "${d}: D183 Z2: no zone offers the size asked ($zWhy): exit 1 with the no-zone message, the existence check and the offerings read and no other call, and hosts.json as it was (plant zn5-count-no-zone)" @('deploy', '-Host', 'agentspace', '-InstanceType', $passedType) @{
      Exit = 1; StdoutAny = $true; StderrLines = @($noZoneMessage); Calls = $zRun
      Check = { & $registryIsAsWritten } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $zOff ([ordered]@{ 'us-east-2a' = 1 }))
      Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    }
  }

  # ============ Case 6: no network listed for us-east-2 is today's behaviour (Z3) ============
  # The file's SubnetId and VpcId, and neither zone read in the calls.
  $zRun = @((Get-ZoneCallStack $stack 'us-east-2'), (Get-ZoneCallImage 'us-east-2' $armParameter), (Get-CallShared 'us-east-2'),
    (Get-ZoneDeployCall $stack 'us-east-2' (Get-ZoneOverrides $stack $fx.SubnetValue $fx.VpcValue $image)), (Get-ZoneCallStack $stack 'us-east-2'))
  foreach ($case in @(@('there is no regions.json at all', $false), @('regions.json names current us-east-2 and lists no network', $true))) {
    $zWhy = $case[0]; $zFile = $case[1]
    Test-ZoneCase "${d}: D183 Z3: when $zWhy, the stack takes the SubnetId and VpcId of stack-parameters.json, and neither the offerings nor the hosts are read (plant zn6-no-net-reads)" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = @($deploying2, $noInstanceId); Calls = $zRun } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
      if ($zFile) { Set-RegionsFile -Current 'us-east-2' -Networks @() }
    }
  }

  # ============ Case 7: another region with no network is refused before anything changes (R7) ============
  # The existence check is the only call, in the record's region: us-east-2, since the record names none.
  $zRun = @((Get-ZoneCallStack $stack 'us-east-2'))
  foreach ($case in @(@('regions.json lists only us-east-2''s network', $true), @('regions.json lists no network', $false))) {
    $zWhy = $case[0]; $zWithEast2 = $case[1]
    Test-ZoneCase "${d}: D183 R7: with current us-east-1 and no network listed for it ($zWhy), a deploy that would create a stack is refused with exit 1 and the no-network message, after the existence check and no other call, with hosts.json as it was (plant zn7-no-refusal)" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = @($noNetworkMessage); Calls = $zRun
      Check = { & $registryIsAsWritten } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer1 ([ordered]@{ 'us-east-1a' = 1 }))
      Set-RegionsFile -Current 'us-east-1' -Networks $(if ($zWithEast2) { @($net2) } else { @() })
    }
  }

  # ============ Case 8: the new host's record carries its region before `cloudformation deploy` (R1, R7) ============
  # A creation that fails leaves the region in the record: step 4's first write names it, and a record that holds no
  # region reads as us-east-2. The calls are not asserted here, only the record. The cases that use a us-east-1 record
  # or write one need story S01's hosts schema (#0493), which takes the `region` member.
  $deployFails = New-Step '' ("An error occurred (ValidationError) when calling the CreateChangeSet operation: not allowed" + "`n") 254
  $deployFailed = 'agentspace: Stack deploy failed; see the stack events in the console.'
  foreach ($case in @(
      @('us-east-1, which has a network listed, has region us-east-1 in its record, after a creation that fails at step 5', 'us-east-1', $net1, $allOffer1, 'us-east-1', $false, '(plants zn8-no-record-region, zn9-create-default)'),
      @('us-east-1, which has a network listed, has region us-east-1 in its record, after a cloudformation deploy that fails', 'us-east-1', $net1, $allOffer1, 'us-east-1', $true, '(plants zn8-no-record-region, zn9-create-default)'),
      @('us-east-2, which has a network listed, has no region in its record', 'us-east-2', $net2, $allOffer2, $null, $false, '(no plant: us-east-2 is the default, and no edit of the story makes a creation write the member for it)'),
      @('us-east-2, with no regions.json, has no region in its record', 'us-east-2', $null, $allOffer2, $null, $false, '(plant zn6-no-net-reads)')
    )) {
    $zWhy = $case[0]; $zCurrent = $case[1]; $zNet = $case[2]; $zOff = $case[3]; $zWant = $case[4]; $zDeployFails = $case[5]; $zTag = $case[6]
    Test-ZoneCase "${d}: D183 R1, R7: a new host made in $zWhy $zTag" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = @($(if ($zDeployFails) { $deployFailed } else { $noInstanceId })); Calls = 'any'
      Check = {
        $zText = if (Test-Path -LiteralPath $fx.HostsFile -PathType Leaf) { [IO.File]::ReadAllText($fx.HostsFile) } else { $null }
        $zGot = Get-RecordMember $zText 'agentspace' 'region'
        if ($null -eq $zWant -and $null -ne $zGot) { 'The record carries a region member, which a writer omits for us-east-2' }
        if ($null -ne $zWant -and $zGot -cne $zWant) { "The record's region is not $zWant" }
        if (@(Get-MadeCalls 'cloudformation deploy').Count -ne 1) { 'cloudformation deploy was not called once, so the record was not read at the step the case means' }
        if (@(Get-MadeCalls 'cloudformation describe-stacks' | Where-Object { $_.Text -ceq (Get-CallShared $(if ($null -eq $zWant) { 'us-east-2' } else { $zWant })) }).Count -ne 1) { 'There is not one read of agentspace-shared in the region the host is made in' }
        if ($zDeployFails -and @(Get-MadeCalls 'cloudformation describe-stacks' | Where-Object { $_.a -cnotcontains 'agentspace-shared' }).Count -ne 1) { 'Step 5 read the stack, though cloudformation deploy failed' } } } -ZSetup {
      $zMore = Get-ZoneAnswers $zOff ([ordered]@{})
      if ($zDeployFails) { $zMore['cloudformation deploy'] = @($deployFails) }
      Set-ZoneStack @($absent, $noOutput) $zMore
      if ($null -ne $zNet) { Set-RegionsFile -Current $zCurrent -Networks @($zNet) }
    }
  }

  # ============ Case 9: an update passes no SubnetId and makes no zone read (Z4) ============
  $updated = New-Step (New-StackDoc -StackName $stack -Status 'CREATE_COMPLETE')
  $zRun = @((Get-ZoneCallStack $stack 'us-east-2'), (Get-ZoneDeployCall $stack 'us-east-2'), (Get-ZoneCallStack $stack 'us-east-2'))
  Test-ZoneCase "${d}: D183 Z4: a stack in CREATE_COMPLETE is updated with no --parameter-overrides at all, so no SubnetId, and neither the offerings nor the hosts are read, though the network lists zones (no plant: no edit of the story's makes an update pass a parameter)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun
    Check = {
      foreach ($zCall in Get-MadeCalls 'cloudformation deploy') { if ($zCall.Text.Contains('SubnetId') -or $zCall.Text.Contains('VpcId')) { 'The update was given a SubnetId or a VpcId' } } } } -ZSetup {
    Set-ZoneStack @($updated) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    Remove-HomePath $fx.ParamsFile
  }
  $zRun = @((Get-ZoneCallStack $stack 'us-east-2'), (Get-ZoneDeployCall $stack 'us-east-2' @('InstanceType=m9g.2xlarge')), (Get-ZoneCallStack $stack 'us-east-2'))
  Test-ZoneCase "${d}: D183 Z4: a stack that exists, deployed with -InstanceType, passes InstanceType alone, with no SubnetId and no zone read (no plant: as the case before)" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    Set-ZoneStack @($updated) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    Remove-HomePath $fx.ParamsFile
  }

  # ============ Case 10: each new read's malformed answer and failure ============
  # The offerings read fails: the sequence stops after it. The hosts read fails: it stops after that. Neither
  # reaches the image read or cloudformation deploy, and hosts.json stays as it was.
  $offerStep = New-Step (New-OfferingsDoc $allOffer2)
  $hostsStep = New-Step (New-ZoneHostsDoc ([ordered]@{ 'us-east-2a' = 1 }))
  $runOffer = @((Get-ZoneCallStack $stack 'us-east-2'), (Get-ZoneCallOfferings 'us-east-2' $arm))
  $runHosts = @((Get-ZoneCallStack $stack 'us-east-2'), (Get-ZoneCallOfferings 'us-east-2' $arm), (Get-ZoneCallHosts 'us-east-2'))
  $signInStep = New-Step '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255
  $noPlantRead = '(no plant: no one edit of the story makes this answer read as a good one)'
  $plantOffer = '(plant zn10-offerings-empty)'
  $offOp = 'ec2 describe-instance-type-offerings'; $hostOp = 'ec2 describe-instances'
  foreach ($case in @(
      @($offOp, 'offerings', 'an answer with no member', (New-Step '{}'), "${unexpectedOfferings}InstanceTypeOfferings.", $plantOffer),
      @($offOp, 'offerings', 'an answer whose member is not a list', (New-Step '{"InstanceTypeOfferings":5}'), "${unexpectedOfferings}InstanceTypeOfferings.", $plantOffer),
      @($offOp, 'offerings', 'an element with no InstanceType', (New-Step '{"InstanceTypeOfferings":[{"Location":"us-east-2a"}]}'), "${unexpectedOfferings}InstanceTypeOfferings[].InstanceType.", $noPlantRead),
      @($offOp, 'offerings', 'an element whose InstanceType is not a string', (New-Step '{"InstanceTypeOfferings":[{"InstanceType":5,"Location":"us-east-2a"}]}'), "${unexpectedOfferings}InstanceTypeOfferings[].InstanceType.", $noPlantRead),
      @($offOp, 'offerings', 'an element with no Location', (New-Step '{"InstanceTypeOfferings":[{"InstanceType":"m9g.large"}]}'), "${unexpectedOfferings}InstanceTypeOfferings[].Location.", $noPlantRead),
      @($offOp, 'offerings', 'a failed read', (New-Step '' 'An error occurred (UnauthorizedOperation) when calling the DescribeInstanceTypeOfferings operation: not allowed' 254), 'agentspace: An error occurred (UnauthorizedOperation) when calling the DescribeInstanceTypeOfferings operation: not allowed', $noPlantRead),
      @($offOp, 'offerings', 'an expired sign-in', $signInStep, $signIn, $noPlantRead),
      @($hostOp, 'hosts', 'an answer with no member', (New-Step '{}'), "${unexpectedHosts}Reservations.", $noPlantRead),
      @($hostOp, 'hosts', 'an answer whose member is not a list', (New-Step '{"Reservations":5}'), "${unexpectedHosts}Reservations.", $noPlantRead),
      @($hostOp, 'hosts', 'a reservation with no Instances', (New-Step '{"Reservations":[{}]}'), "${unexpectedHosts}Reservations[].Instances.", $noPlantRead),
      @($hostOp, 'hosts', 'an instance with no Placement', (New-Step '{"Reservations":[{"Instances":[{}]}]}'), "${unexpectedHosts}Reservations[].Instances[].Placement.AvailabilityZone.", $noPlantRead),
      @($hostOp, 'hosts', 'an instance whose AvailabilityZone is not a string', (New-Step '{"Reservations":[{"Instances":[{"Placement":{"AvailabilityZone":5}}]}]}'), "${unexpectedHosts}Reservations[].Instances[].Placement.AvailabilityZone.", $noPlantRead),
      @($hostOp, 'hosts', 'a failed read', (New-Step '' 'An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: not allowed' 254), 'agentspace: An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: not allowed', $noPlantRead),
      @($hostOp, 'hosts', 'an expired sign-in', $signInStep, $signIn, $noPlantRead)
    )) {
    $zOp = $case[0]; $zWhich = $case[1]; $zWhy = $case[2]; $zStep = $case[3]; $zLine = $case[4]; $zTag = $case[5]
    $zWant = if ($zWhich -ceq 'offerings') { $runOffer } else { $runHosts }
    # The bare key of the read that fails takes the bad step; the other read answers as it should.
    $zMore = @{ 'ec2 describe-instance-type-offerings' = @($offerStep); 'ec2 describe-instances' = @($hostsStep) }
    $zMore[$zOp] = @($zStep)
    Test-ZoneCase "${d}: D183 Z1, Z2: the $zWhich read of a creation given $zWhy fails deploy with exit 1 and its message, with no later call, and hosts.json as it was $zTag" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = @($zLine); Calls = $zWant
      Check = { & $registryIsAsWritten } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) $zMore
      Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    }
  }

  # ============ Case 11: every call of a creation carries its region (R2, R7) ============
  # us-east-1 has a network; its whole creation, but the existence check, reads and deploys in us-east-1, the progress
  # line names it, and the new stack takes us-east-1b's subnet, since 1a holds one host. The existence check names
  # the record's region, us-east-2, since the record names none.
  $zRun = Get-ZoneRun -Region 'us-east-1' -Zone 'us-east-1b'
  Test-ZoneCase "${d}: D183 R2, R7: with current us-east-1 and a network listed for it, the offerings read, the hosts read, the image read, cloudformation deploy and step 5's read each carry --region us-east-1, the existence check carries the record's us-east-2, and the stack takes us-east-1b's subnet and the network's VPC (plants zn1-fewest-most, zn2-tie-last, zn9-create-default)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = @($deploying1, $noInstanceId); Calls = $zRun
    Check = { Get-ZoneRegionProblems -Current 'us-east-1' -Record 'us-east-2' } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer1 ([ordered]@{ 'us-east-1a' = 1 }))
    Set-RegionsFile -Current 'us-east-1' -Networks @($net2, $net1)
  }
  # And us-east-2's own calls carry us-east-2 when the file's current is us-east-2 and lists both networks.
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 R2, R7: with current us-east-2 and both networks listed, every call carries --region us-east-2 and the stack takes a us-east-2 subnet (plants zn1-fewest-most, zn2-tie-last)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = @($deploying2, $noInstanceId); Calls = $zRun
    Check = { Get-ZoneRegionProblems -Current 'us-east-2' -Record 'us-east-2' } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net1, $net2)
  }

  # ============ Case 12: a linux/amd64 host's ladder ============
  # The offerings read asks for linux/amd64's eighteen types, and the new stack takes the platform's image and type last.
  $ampStack = 'agentspace-linux-amd64-host-agentspace'
  $ampRecord = '{"project":"agentspace","platform":"linux/amd64","stack":"' + $ampStack + '","state":"creating","last_attempt_at":"2026-01-01T00:00:00Z"}'
  $amd = Get-LadderTypes 'linux/amd64'
  $zRun = Get-ZoneRun -ForStack $ampStack -Types $amd -Zone 'us-east-2b' -Tail @('InstanceType=m8a.xlarge') -Parameter $amdParameter
  Test-ZoneCase "${d}: D183 Z2: a linux/amd64 host's creation asks the offerings read for linux/amd64's eighteen types, and the new stack takes us-east-2b's subnet, the platform's image and its type last (plants xt3-amd64-ladder-no-4xl, zn1-fewest-most, zn2-tie-last)" @('deploy', '-Host', 'agentspace', '-Platform', 'linux/amd64') @{
    Exit = 1; StdoutAny = $true; StderrLines = @("agentspace: Stack '$ampStack' has no InstanceId output."); Calls = $zRun } -ZSetup {
    $zOffered = [ordered]@{ 'us-east-2a' = $amd; 'us-east-2b' = $amd; 'us-east-2c' = $amd }
    Set-ZoneStack @($absent, (New-Step (New-StackDoc -StackName $ampStack))) (Get-ZoneAnswers $zOffered ([ordered]@{ 'us-east-2a' = 2 })) -ForStack $ampStack -Records @((New-BoxRecord), $ampRecord)
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }

  # ============ Case 13: a size asked that is not in the ladder ============
  # The offerings read asks for the ladder's eighteen types and then that type.
  $metal = 'm9g.metal-24xl'
  $zRun = Get-ZoneRun -Zone 'us-east-2b' -Types (Get-LadderTypes 'linux/arm64' $metal) -Tail @("InstanceType=$metal")
  Test-ZoneCase "${d}: D183 Z2: -InstanceType $metal, which is not in the ladder, is the nineteenth type of the offerings read, after the ladder's eighteen (plants zn1-fewest-most, zn2-tie-last)" @('deploy', '-Host', 'agentspace', '-InstanceType', $metal) @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun } -ZSetup {
    $zOffered = [ordered]@{ 'us-east-2a' = ($arm + $metal); 'us-east-2b' = ($arm + $metal); 'us-east-2c' = ($arm + $metal) }
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $zOffered ([ordered]@{ 'us-east-2a' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }

  # ============ Case 14: an update names the record's region and reads no regions.json (R2) ============
  # The record names us-east-1 (story S01's member, #0493) and regions.json names us-east-2 and is not valid, so a
  # read of it would fail: an update reads none, and every call names us-east-1. The record still names it after.
  $zRun = @((Get-ZoneCallStack $stack 'us-east-1'), (Get-ZoneDeployCall $stack 'us-east-1' @('InstanceType=m9g.2xlarge')), (Get-ZoneCallStack $stack 'us-east-1'))
  Test-ZoneCase "${d}: D183 R2: a stack that exists, whose record names us-east-1, is updated with every call naming us-east-1, though the current region is another and regions.json is not valid, and the record still names us-east-1 (no plant: the story's plants edit a creation alone, and the update's region is the record's own)" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = $zRun
    Check = {
      Get-ZoneRegionProblems -Current 'us-east-1' -Record 'us-east-1'
      $zText = if (Test-Path -LiteralPath $fx.HostsFile -PathType Leaf) { [IO.File]::ReadAllText($fx.HostsFile) } else { $null }
      if ((Get-RecordMember $zText 'agentspace' 'region') -cne 'us-east-1') { "The record's region is not us-east-1" } } } -ZSetup {
    Set-ZoneStack @($updated) @{} -Records @((New-BoxRecord), (New-RegionRecord 'us-east-1'))
    Set-RegionsText "not json`n"
  }

  # ============ Case 15: a regions.json that cannot be read ============
  # Each fails `deploy` with exit 1 after the existence check and no other call, and hosts.json is as it was.
  # The file's path is the throwaway home's own, so the message is matched by its form.
  $zRun = @((Get-ZoneCallStack $stack 'us-east-2'))
  foreach ($case in @(
      @('is not JSON', { Set-RegionsText "not json`n" }, 're:^agentspace: .*regions\.json is not valid\.$'),
      @('is JSON of another form, with no networks member', { Set-RegionsText ('{"version":0,"current":"us-east-2"}' + "`n") }, 're:^agentspace: .*regions\.json is not valid\.$'),
      @('is a folder', { New-HomeFolder (Join-Path $fx.Agentspace 'regions.json') }, 're:^agentspace: Cannot read .*regions\.json\.$')
    )) {
    $zWhy = $case[0]; $zWrite = $case[1]; $zLine = $case[2]
    Test-ZoneCase "${d}: D183 R7: a regions.json that $zWhy fails a creation with exit 1 and the spec's message for it, after the existence check and no other call, with hosts.json as it was (no plant: none of the story's plants edits the read of the file)" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = @($zLine); Calls = $zRun
      Check = { & $registryIsAsWritten } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 1 }))
      & $zWrite
    }
  }
}
Exit-ConformanceRun
