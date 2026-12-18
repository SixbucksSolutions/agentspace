#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the zone a stack `deploy` creates goes in (docs/operator.md, "deploy" steps 2 and 3
# for a stack it creates, "Calls by command", "The host registry, as the operator uses it"; docs/state.md,
# "The host registry"; D183 R7 and Z1 to Z5, D184 L3 and L4). Card #0495 (E1.11-T01-S03), the cases of its
# "Done when": the zone with the fewest agentspace hosts that offers the platform's whole size ladder, the
# fall-back to the zones that offer the type passed, no stack when none does, today's behaviour with no
# network listed for us-east-2, the refusal of another region with no network, the host record's `region`,
# an update that passes no SubnetId, and the malformed or failed answer of each new read.
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh` and `scp` that
# log every call and answer from files beside them (conformance/operator/host-commands-common.ps1), a
# made-up public key, the home's throwaway CA, a stack parameters file the fixture writes, and a
# regions.json the case writes. A creation reads, in this order and only when the current region has a
# network listed (Z3): `ec2 describe-instance-type-offerings --location-type availability-zone --filters
# Name=instance-type,Values=<the ladder's types, comma-joined, then the type passed when it is not in the
# ladder>`, then, only when a zone can be a candidate, `ec2 describe-instances --filters
# Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* Name=instance-state-name,Values=pending,
# running,shutting-down,stopping,stopped`. The zone's subnet and the network's VPC are `SubnetId=` and
# `VpcId=` in `cloudformation deploy`'s overrides, in the places the file's are today. Every case ends
# `deploy` at step 5 with a stack that has no InstanceId output, so that `sync` never runs, but the cases
# of the record's `region`, which run the whole flow with ssh and scp stand-ins that succeed, and PATH
# holds no go.
#
# The order of the new reads among the existing calls is checked as far as the spec fixes it: the
# existence check first, the zone reads in their order, the image's `ssm get-parameter` before `cloudformation
# deploy`, and `cloudformation deploy` after every read. The place of `ssm get-parameter` among the zone
# reads is not fixed, so no case asserts it (the helper Get-ZoneCallProblems takes it out of the sequence).
#
# Not settled when this file was written, each in ONE place so that a change is one edit:
# - regions.json's exact form is story S02's (#0494): Set-RegionsFile writes it, in the pinned shape
#   `{ version, current, networks: [ { region, vpc, subnets: [ { zone, subnet } ] } ] }`.
# - The record's `region` member is story S01's (#0493): `region`, after `platform`, omitted for us-east-2
#   (D183 R1). Case 8 reads it with Get-RecordMember.
# - The message of a deploy with no zone to use ($noZoneMessage) and of a region with no network
#   ($noNetworkMessage), and the members the malformed answers of the two new reads name
#   ($memberOfferings, $memberHostZones).
#
# Cases: 1 to 4 the zone choice (Z1, Z2); 5 no zone at all; 6 no network listed for us-east-2 (Z3); 7 another
# region with no network; 8 the record's region (R1, R7); 9 an update (Z4); 10 each new read's malformed
# answer and failure; 11 every new call carries the current region (R2, R7); 12 a linux/amd64 ladder;
# 13 a type passed that is not in the ladder. Cases 1 to 11 are the story's list; 12 and 13 are added.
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

# ---- The wording and members that are not settled (see the header); each is the one place to change ----
# A deploy with no zone to use (case 5): `agentspace: ` first, and the type passed named. The text is the story's.
$passedType = 'm9g.2xlarge'
$noZoneMessage = 're:^agentspace: .*' + [regex]::Escape($passedType)
# A current region with no network listed (case 7): `agentspace: ` first, naming the command that makes one.
$noNetworkMessage = 're:^agentspace: .*network -Region us-east-1'
# The member each new read's answer MUST hold (case 10): `agentspace: Unexpected answer from ec2 <operation>: no <member>.`
$memberOfferings = 'InstanceTypeOfferings'
$memberHostZones = 'Reservations'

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

# ---- The platforms' size ladders, in crates/agentspace-driver-ec2/src/sizes.rs's order (xs, s, m, l, xl) ----
# The one place this file restates them; only the two Linux platforms are used here.
$ladders = @{
  'linux/arm64' = @('c9g.large', 'm9g.large', 'm9g.xlarge', 'm9g.2xlarge', 'm9g.4xlarge')
  'linux/amd64' = @('c8a.large', 'm8a.large', 'm8a.xlarge', 'm8a.2xlarge', 'm8a.4xlarge')
}
# The types the offerings read asks for: the platform's ladder, then the type passed when it is not in it.
function Get-LadderTypes([string]$Platform = 'linux/arm64', [string]$Passed = '') {
  $t = @($ladders[$Platform])
  if ($Passed -and $t -cnotcontains $Passed) { $t += $Passed }
  , $t
}

# ---- regions.json ----
# The file's form is story S02's (#0494), not merged when this was written: this one helper writes it, in the
# pinned shape (`version` first as stack-parameters.json's form has it, then `current` and `networks`, each
# network its `region`, `vpc` and `subnets` of `zone` and `subnet`). A change to the form is a change here.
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
  $path = Join-Path $script:Fx.Agentspace 'regions.json'
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $path), $text + "`n")
}
function Remove-RegionsFile { Remove-HomePath (Join-Path $script:Fx.Agentspace 'regions.json') }
# A network of $Region over the zones named, in the order given, with the made-up subnets above.
function New-ZoneNetwork([string]$Region, [string]$Vpc, [string[]]$Zones) {
  $s = [ordered]@{}
  foreach ($z in $Zones) { $s[$z] = $zoneSubnets[$z] }
  @{ Region = $Region; Vpc = $Vpc; Subnets = $s }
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
function Get-ZoneCallStack([string]$Stack) { 'cloudformation describe-stacks --region re:^us-east-[12]$ --output json --stack-name ' + $Stack }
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

# What the log of aws calls shows against a wanted sequence. $Want holds every call but the image read, in order;
# the image read, `ssm get-parameter`, is taken out of the log first, since its place among the zone reads is not
# fixed: $Image says whether it MUST be made once ('once'), MUST NOT be made ('none'), or MAY be made ('either'), and
# when it is made it MUST match $ImageCall and come after the first call and before `cloudformation deploy`.
function Get-ZoneCallProblems {
  param([Parameter(Mandatory)][AllowEmptyCollection()][object[]]$Want, [string]$ImageCall = '', [ValidateSet('once', 'none', 'either')][string]$Image = 'once')
  $p = [System.Collections.Generic.List[string]]::new()
  $all = @(Get-AwsCalls)
  $isImage = { param($c) $c.a.Count -ge 2 -and $c.a[0] -ceq 'ssm' -and $c.a[1] -ceq 'get-parameter' }
  $images = @($all | Where-Object { & $isImage $_ })
  $rest = @($all | Where-Object { -not (& $isImage $_) })
  if ($Image -ceq 'once' -and $images.Count -ne 1) { $p.Add("ssm get-parameter was called $($images.Count) times, not once") }
  if ($Image -ceq 'none' -and $images.Count -ne 0) { $p.Add("ssm get-parameter was called $($images.Count) times, not never") }
  if ($Image -cne 'none' -and $images.Count -ge 1 -and $ImageCall) {
    if (-not (Test-CallMatch $ImageCall $images[0].a)) { $p.Add('The ssm get-parameter call is not the one the spec gives') }
  }
  Add-CallProblem $p 'The AWS CLI' $rest $Want
  if ($images.Count -ge 1) {
    $at = -1; $deployAt = -1
    for ($i = 0; $i -lt $all.Count; $i++) {
      if ($at -lt 0 -and (& $isImage $all[$i])) { $at = $i }
      if ($deployAt -lt 0 -and $all[$i].a.Count -ge 2 -and $all[$i].a[0] -ceq 'cloudformation' -and $all[$i].a[1] -ceq 'deploy') { $deployAt = $i }
    }
    if ($at -eq 0) { $p.Add('ssm get-parameter came before the existence check') }
    if ($deployAt -ge 0 -and $at -gt $deployAt) { $p.Add('ssm get-parameter came after cloudformation deploy') }
  }
  $p.ToArray()
}

# The calls of one operation, by the start of their arguments joined by single spaces.
function Get-MadeCalls([string]$Prefix) { @(Get-AwsCalls | Where-Object { $_.Text -like "$Prefix*" }) }

# Every call of the four kinds that carry the region by spec (R2, R7) holds `--region <Region>`, and no other.
# A problem names the call's operation and never a value.
function Get-ZoneRegionProblems([string]$Region) {
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($c in Get-AwsCalls) {
    $op = if ($c.a.Count -ge 2) { $c.a[0] + ' ' + $c.a[1] } else { '' }
    $isHosts = $op -ceq 'ec2 describe-instances' -and $c.Text.Contains('Name=tag:project')
    if ($op -cne 'ec2 describe-instance-type-offerings' -and $op -cne 'ssm get-parameter' -and $op -cne 'cloudformation deploy' -and -not $isHosts) { continue }
    $i = [array]::IndexOf($c.a, '--region')
    if ($i -lt 0 -or $i + 1 -ge $c.a.Count -or $c.a[$i + 1] -cne $Region) { $p.Add("The $op call does not carry --region $Region") }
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
  # The calls of a creation that makes both zone reads and then deploys, but for the image read.
  function Get-ZoneRun {
    param([string]$ForStack = $stack, [string]$Region = 'us-east-2', [string[]]$Types = $arm, [Parameter(Mandatory)][string]$Zone, [string[]]$Tail = @())
    $n = if ($Region -ceq 'us-east-2') { $net2 } else { $net1 }
    @((Get-ZoneCallStack $ForStack), (Get-ZoneCallOfferings $Region $Types), (Get-ZoneCallHosts $Region),
      (Get-ZoneDeployCall $ForStack $Region (Get-ZoneOverrides $ForStack $n.Subnets[$Zone] $n.Vpc $image $Tail)), (Get-ZoneCallStack $ForStack))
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

  # ============ Case 1 to 4: the zone choice (Z1, Z2) ============
  # Case 1: six hosts in 2a and none elsewhere places the new host in 2b, the first of the two zones with none.
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 Z1: six hosts in us-east-2a and none elsewhere, every zone offering the whole ladder: the new stack takes us-east-2b's subnet and the network's VPC, after one offerings read and one hosts read" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # Case 2: a tie goes to the first zone by name, among the fewest. The network, the offerings and the hosts are
  # listed out of name order, so a first-listed zone is not taken for the first by name.
  $netCba = New-ZoneNetwork 'us-east-2' $vpcEast2 @('us-east-2c', 'us-east-2b', 'us-east-2a')
  $offerCab = [ordered]@{ 'us-east-2c' = $arm; 'us-east-2a' = $arm; 'us-east-2b' = $arm }
  $zRun = Get-ZoneRun -Zone 'us-east-2a'
  Test-ZoneCase "${d}: D183 Z1: a tie, one host in each of us-east-2a, us-east-2b and us-east-2c, goes to the first zone by name, us-east-2a, whatever order the network and the answers list the zones in" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $offerCab ([ordered]@{ 'us-east-2c' = 1; 'us-east-2a' = 1; 'us-east-2b' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($netCba)
  }
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 Z1: a tie among the fewest, us-east-2b and us-east-2c with one host each and us-east-2a with two, goes to the first of those two by name, us-east-2b" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $offerCab ([ordered]@{ 'us-east-2c' = 1; 'us-east-2a' = 2; 'us-east-2b' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($netCba)
  }
  $zRun = Get-ZoneRun -Zone 'us-east-2a'
  Test-ZoneCase "${d}: D183 Z1: no agentspace host in the region at all, which the hosts read answers with an empty list, goes to the first zone by name, us-east-2a" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $offerCab ([ordered]@{}))
    Set-RegionsFile -Current 'us-east-2' -Networks @($netCba)
  }
  # Case 3: a zone that lacks one ladder type is passed over though it holds the fewest hosts (Z2).
  $lacksXl = @($arm | Where-Object { $_ -cne 'm9g.4xlarge' })
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 Z2: us-east-2a, which has no host but lacks m9g.4xlarge, is passed over for us-east-2b, which has one host and the whole ladder" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers ([ordered]@{ 'us-east-2a' = $lacksXl; 'us-east-2b' = $arm; 'us-east-2c' = $arm }) ([ordered]@{ 'us-east-2b' = 1; 'us-east-2c' = 2 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # A zone that offers the whole ladder but has no subnet in the region's network is not a candidate (Z3).
  $zRun = Get-ZoneRun -Zone 'us-east-2a'
  Test-ZoneCase "${d}: D183 Z3: a zone that offers the whole ladder and holds no host, but has no subnet in the network, is not a candidate: the stack takes the network's own us-east-2a" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    $zOffered = [ordered]@{ 'us-east-2a' = $arm; 'us-east-2b' = $arm; 'us-east-2c' = $arm; 'us-east-2d' = $arm }
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $zOffered ([ordered]@{ 'us-east-2a' = 1; 'us-east-2b' = 1; 'us-east-2c' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
  # Case 4: no zone offers the whole ladder, so the candidates are the zones that offer the type passed, and the
  # fewest hosts among those wins, though a zone that does not offer it has fewer still.
  $zRun = Get-ZoneRun -Zone 'us-east-2c' -Types (Get-LadderTypes 'linux/arm64' $passedType) -Tail @("InstanceType=$passedType")
  $zOffered = [ordered]@{
    'us-east-2a' = @($arm | Where-Object { $_ -cne $passedType })
    'us-east-2b' = @($arm | Where-Object { $_ -cne 'c9g.large' })
    'us-east-2c' = @($arm | Where-Object { $_ -cne 'm9g.4xlarge' })
  }
  Test-ZoneCase "${d}: D183 Z2: with no zone offering the whole ladder, the candidates are the zones that offer the type passed, ${passedType}: us-east-2c, with one host, wins over us-east-2b with three and over us-east-2a, which has none but lacks the type" @('deploy', '-Host', 'agentspace', '-InstanceType', $passedType) @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $zOffered ([ordered]@{ 'us-east-2b' = 3; 'us-east-2c' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }

  # ============ Case 5: no zone offers even the type passed ============
  # Exit 1, no `cloudformation deploy`, no hosts read, and hosts.json as written: the record holds no instance_type,
  # full_run_at or fingerprint, so step 4 has nothing to remove, and no step before it writes the registry.
  $zRun = @((Get-ZoneCallStack $stack), (Get-ZoneCallOfferings 'us-east-2' (Get-LadderTypes 'linux/arm64' $passedType)))
  foreach ($case in @(
      @('every zone offers the ladder but not the type passed', [ordered]@{ 'us-east-2a' = @($arm | Where-Object { $_ -cne $passedType }); 'us-east-2b' = @($arm | Where-Object { $_ -cne $passedType }); 'us-east-2c' = @($arm | Where-Object { $_ -cne $passedType }) }),
      @('the offerings read answers with no zone at all', [ordered]@{})
    )) {
    $zWhy = $case[0]; $zOff = $case[1]
    Test-ZoneCase "${d}: D183 Z2: no zone offers the type passed ($zWhy): exit 1 with an agentspace: message that names $passedType, no hosts read, no cloudformation deploy, and hosts.json as it was" @('deploy', '-Host', 'agentspace', '-InstanceType', $passedType) @{
      Exit = 1; StdoutAny = $true; StderrLines = @($noZoneMessage); Calls = 'any'
      Check = {
        Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image either
        if (@(Get-MadeCalls 'cloudformation deploy').Count -gt 0) { 'cloudformation deploy was called' }
        if (@(Get-MadeCalls 'ec2 describe-instances').Count -gt 0) { 'ec2 describe-instances was called' }
        & $registryIsAsWritten } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $zOff ([ordered]@{ 'us-east-2a' = 1 }))
      Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    }
  }

  # ============ Case 6: no network listed for us-east-2 is today's behaviour (Z3) ============
  # The file's SubnetId and VpcId, and neither read in the call log.
  $zRun = @((Get-ZoneCallStack $stack),
    (Get-ZoneDeployCall $stack 'us-east-2' (Get-ZoneOverrides $stack $fx.SubnetValue $fx.VpcValue $image)), (Get-ZoneCallStack $stack))
  foreach ($case in @(@('there is no regions.json at all', $false), @('regions.json names current us-east-2 and lists no network', $true))) {
    $zWhy = $case[0]; $zFile = $case[1]
    Test-ZoneCase "${d}: D183 Z3: when $zWhy, the stack takes the SubnetId and VpcId of stack-parameters.json, and neither the offerings nor the hosts are read" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
      Check = {
        Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once
        if (@(Get-MadeCalls 'ec2 describe-instance-type-offerings').Count -gt 0) { 'ec2 describe-instance-type-offerings was called' }
        if (@(Get-MadeCalls 'ec2 describe-instances').Count -gt 0) { 'ec2 describe-instances was called' } } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
      if ($zFile) { Set-RegionsFile -Current 'us-east-2' -Networks @() }
    }
  }

  # ============ Case 7: another region with no network is refused before anything changes (R7) ============
  foreach ($case in @(@('regions.json lists only us-east-2''s network', $true), @('regions.json lists no network', $false))) {
    $zWhy = $case[0]; $zWithEast2 = $case[1]
    Test-ZoneCase "${d}: D183 R7: with current us-east-1 and no network listed for it ($zWhy), a deploy that would create a stack is refused with exit 1 and a message naming network -Region us-east-1, before cloudformation deploy, with no zone read and hosts.json as it was" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = @($noNetworkMessage); Calls = 'any'
      Check = {
        foreach ($zOp in 'cloudformation deploy', 'ec2 describe-instance-type-offerings', 'ec2 describe-instances') {
          if (@(Get-MadeCalls $zOp).Count -gt 0) { "$zOp was called" }
        }
        & $registryIsAsWritten } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer1 ([ordered]@{ 'us-east-1a' = 1 }))
      Set-RegionsFile -Current 'us-east-1' -Networks $(if ($zWithEast2) { @($net2) } else { @() })
    }
  }

  # ============ Case 8: the new host's record carries its region (R1, R7) ============
  # The whole flow runs: the stack answers with an InstanceId and an InstanceType, and sync's ssh and scp succeed.
  $stackDone = New-Step (New-StackDoc -StackName $stack -Id $idNew -Status 'CREATE_COMPLETE')
  foreach ($case in @(
      @('us-east-1, which has a network listed, has region us-east-1 in its record', 'us-east-1', $net1, $allOffer1, 'us-east-1'),
      @('us-east-2, which has a network listed, has no region in its record', 'us-east-2', $net2, $allOffer2, $null),
      @('us-east-2, with no regions.json, has no region in its record', 'us-east-2', $null, $allOffer2, $null)
    )) {
    $zWhy = $case[0]; $zCurrent = $case[1]; $zNet = $case[2]; $zOff = $case[3]; $zWant = $case[4]
    Test-ZoneCase "${d}: D183 R1, R7: a new host made in $zWhy" @('deploy', '-Host', 'agentspace') @{
      Exit = 0; StdoutAny = $true; Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'
      Check = {
        $zText = if (Test-Path -LiteralPath $fx.HostsFile -PathType Leaf) { [IO.File]::ReadAllText($fx.HostsFile) } else { $null }
        $zGot = Get-RecordMember $zText 'agentspace' 'region'
        if ($null -eq $zWant -and $null -ne $zGot) { 'The record carries a region member, which a writer omits for us-east-2' }
        if ($null -ne $zWant -and $zGot -cne $zWant) { "The record's region is not $zWant" }
        if ($null -eq (Get-RecordMember $zText 'agentspace' 'instance_id')) { 'The record holds no instance ID, so the flow did not reach step 5' } } } -ZSetup {
      Set-ZoneStack @($absent, $stackDone) (Merge-Scenario (Get-HealthyAnswers -Id $script:IdNew) (Get-ZoneAnswers $zOff ([ordered]@{})))
      if ($null -ne $zNet) { Set-RegionsFile -Current $zCurrent -Networks @($zNet) }
    }
  }

  # ============ Case 9: an update passes no SubnetId and makes no zone read (Z4) ============
  $updated = New-Step (New-StackDoc -StackName $stack -Status 'CREATE_COMPLETE')
  $zRun = @((Get-ZoneCallStack $stack), (Get-ZoneDeployCall $stack 'us-east-2'), (Get-ZoneCallStack $stack))
  Test-ZoneCase "${d}: D183 Z4: a stack in CREATE_COMPLETE is updated with no --parameter-overrides at all, so no SubnetId, and neither the offerings nor the hosts are read, though the network lists zones" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = {
      Get-ZoneCallProblems -Want $zRun -Image none
      foreach ($zCall in Get-MadeCalls 'cloudformation deploy') { if ($zCall.Text.Contains('SubnetId') -or $zCall.Text.Contains('VpcId')) { 'The update was given a SubnetId or a VpcId' } } } } -ZSetup {
    Set-ZoneStack @($updated) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    Remove-HomePath $fx.ParamsFile
  }
  $zRun = @((Get-ZoneCallStack $stack), (Get-ZoneDeployCall $stack 'us-east-2' @('InstanceType=m9g.2xlarge')), (Get-ZoneCallStack $stack))
  Test-ZoneCase "${d}: D183 Z4: a stack that exists, deployed with -InstanceType, passes InstanceType alone, with no SubnetId and no zone read" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -Image none } } -ZSetup {
    Set-ZoneStack @($updated) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    Remove-HomePath $fx.ParamsFile
  }

  # ============ Case 10: each new read's malformed answer and failure ============
  # The offerings read fails: the sequence stops after it. The hosts read fails: it stops after that. Neither
  # reaches cloudformation deploy, and hosts.json stays as it was.
  $offerStep = New-Step (New-OfferingsDoc $allOffer2)
  $hostsStep = New-Step (New-ZoneHostsDoc ([ordered]@{ 'us-east-2a' = 1 }))
  $runOffer = @((Get-ZoneCallStack $stack), (Get-ZoneCallOfferings 'us-east-2' $arm))
  $runHosts = @((Get-ZoneCallStack $stack), (Get-ZoneCallOfferings 'us-east-2' $arm), (Get-ZoneCallHosts 'us-east-2'))
  $signInStep = New-Step '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255
  foreach ($case in @(
      @('ec2 describe-instance-type-offerings', 'offerings', 'an answer with no member', (New-Step '{}'), "agentspace: Unexpected answer from ec2 describe-instance-type-offerings: no $memberOfferings."),
      @('ec2 describe-instance-type-offerings', 'offerings', 'an answer whose member is not a list', (New-Step '{"InstanceTypeOfferings":5}'), "agentspace: Unexpected answer from ec2 describe-instance-type-offerings: no $memberOfferings."),
      @('ec2 describe-instance-type-offerings', 'offerings', 'a failed read', (New-Step '' 'An error occurred (UnauthorizedOperation) when calling the DescribeInstanceTypeOfferings operation: not allowed' 254), 'agentspace: An error occurred (UnauthorizedOperation) when calling the DescribeInstanceTypeOfferings operation: not allowed'),
      @('ec2 describe-instance-type-offerings', 'offerings', 'an expired sign-in', $signInStep, $signIn),
      @('ec2 describe-instances', 'hosts', 'an answer with no member', (New-Step '{}'), "agentspace: Unexpected answer from ec2 describe-instances: no $memberHostZones."),
      @('ec2 describe-instances', 'hosts', 'an answer whose member is not a list', (New-Step '{"Reservations":5}'), "agentspace: Unexpected answer from ec2 describe-instances: no $memberHostZones."),
      @('ec2 describe-instances', 'hosts', 'a failed read', (New-Step '' 'An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: not allowed' 254), 'agentspace: An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: not allowed'),
      @('ec2 describe-instances', 'hosts', 'an expired sign-in', $signInStep, $signIn)
    )) {
    $zOp = $case[0]; $zWhich = $case[1]; $zWhy = $case[2]; $zStep = $case[3]; $zLine = $case[4]
    $zWant = if ($zWhich -ceq 'offerings') { $runOffer } else { $runHosts }
    # The bare key of the read that fails takes the bad step; the other read answers as it should.
    $zMore = @{ 'ec2 describe-instance-type-offerings' = @($offerStep); 'ec2 describe-instances' = @($hostsStep) }
    $zMore[$zOp] = @($zStep)
    Test-ZoneCase "${d}: D183 Z1, Z2: the $zWhich read of a creation given $zWhy fails deploy with exit 1 and its message, before cloudformation deploy, with hosts.json as it was" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; StdoutAny = $true; StderrLines = @($zLine); Calls = 'any'
      Check = {
        Get-ZoneCallProblems -Want $zWant -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image either
        & $registryIsAsWritten } } -ZSetup {
      Set-ZoneStack @($absent, $noOutput) $zMore
      Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
    }
  }

  # ============ Case 11: every new call carries the current region (R2, R7) ============
  # us-east-1 has a network; its whole creation reads and deploys in us-east-1, and the new stack takes us-east-1b's
  # subnet, since 1a holds one host.
  $zRun = Get-ZoneRun -Region 'us-east-1' -Zone 'us-east-1b'
  Test-ZoneCase "${d}: D183 R2, R7: with current us-east-1 and a network listed for it, the offerings read, the hosts read, the image read and cloudformation deploy each carry --region us-east-1 and none carries us-east-2, and the stack takes us-east-1b's subnet and the network's VPC" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = {
      Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-1' $armParameter) -Image once
      Get-ZoneRegionProblems 'us-east-1' } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer1 ([ordered]@{ 'us-east-1a' = 1 }))
    Set-RegionsFile -Current 'us-east-1' -Networks @($net2, $net1)
  }
  # And us-east-2's own calls carry us-east-2 when the file's current is us-east-2 and lists both networks.
  $zRun = Get-ZoneRun -Zone 'us-east-2b'
  Test-ZoneCase "${d}: D183 R2, R7: with current us-east-2 and both networks listed, the same four calls carry --region us-east-2 and the stack takes a us-east-2 subnet" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = {
      Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once
      Get-ZoneRegionProblems 'us-east-2' } } -ZSetup {
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $allOffer2 ([ordered]@{ 'us-east-2a' = 6 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net1, $net2)
  }

  # ============ Case 12: a linux/amd64 host's ladder ============
  # The offerings read asks for linux/amd64's five types, and the new stack takes the platform's image and type last.
  $ampStack = 'agentspace-linux-amd64-host-agentspace'
  $ampRecord = '{"project":"agentspace","platform":"linux/amd64","stack":"' + $ampStack + '","state":"creating","last_attempt_at":"2026-01-01T00:00:00Z"}'
  $amd = Get-LadderTypes 'linux/amd64'
  $zRun = @((Get-ZoneCallStack $ampStack), (Get-ZoneCallOfferings 'us-east-2' $amd), (Get-ZoneCallHosts 'us-east-2'),
    (Get-ZoneDeployCall $ampStack 'us-east-2' (Get-ZoneOverrides $ampStack $net2.Subnets['us-east-2b'] $net2.Vpc $image @('InstanceType=m8a.xlarge'))), (Get-ZoneCallStack $ampStack))
  Test-ZoneCase "${d}: D183 Z2: a linux/amd64 host's creation asks the offerings read for linux/amd64's five types, and the new stack takes us-east-2b's subnet, the platform's image and its type last" @('deploy', '-Host', 'agentspace', '-Platform', 'linux/amd64') @{
    Exit = 1; StdoutAny = $true; StderrLines = @("agentspace: Stack '$ampStack' has no InstanceId output."); Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $amdParameter) -Image once } } -ZSetup {
    $zOffered = [ordered]@{ 'us-east-2a' = $amd; 'us-east-2b' = $amd; 'us-east-2c' = $amd }
    Set-ZoneStack @($absent, (New-Step (New-StackDoc -StackName $ampStack))) (Get-ZoneAnswers $zOffered ([ordered]@{ 'us-east-2a' = 2 })) -ForStack $ampStack -Records @((New-BoxRecord), $ampRecord)
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }

  # ============ Case 13: a type passed that is not in the ladder ============
  # The offerings read asks for the ladder's five types and then that type.
  $metal = 'm9g.metal-24xl'
  $zRun = Get-ZoneRun -Zone 'us-east-2b' -Types (Get-LadderTypes 'linux/arm64' $metal) -Tail @("InstanceType=$metal")
  Test-ZoneCase "${d}: D183 Z2: -InstanceType $metal, which is not in the ladder, is the sixth type of the offerings read, after the ladder's five" @('deploy', '-Host', 'agentspace', '-InstanceType', $metal) @{
    Exit = 1; StdoutAny = $true; StderrLines = $createdOk; Calls = 'any'
    Check = { Get-ZoneCallProblems -Want $zRun -ImageCall (Get-ZoneCallImage 'us-east-2' $armParameter) -Image once } } -ZSetup {
    $zOffered = [ordered]@{ 'us-east-2a' = ($arm + $metal); 'us-east-2b' = ($arm + $metal); 'us-east-2c' = ($arm + $metal) }
    Set-ZoneStack @($absent, $noOutput) (Get-ZoneAnswers $zOffered ([ordered]@{ 'us-east-2a' = 1 }))
    Set-RegionsFile -Current 'us-east-2' -Networks @($net2)
  }
}
Exit-ConformanceRun
