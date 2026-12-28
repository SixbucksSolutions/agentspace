#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what a region's new hosts share (docs/operator.md, "What a new host shares", "shared",
# "deploy" and "retire"; D244 B1). Card #0646 (E1.19-T01-S01). The program under test is the one
# AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from conformance/defaults.ps1 (docs/conformance.md,
# "Naming the program under test").
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh` and `scp` that log every
# call and answer from files beside them (conformance/operator/host-commands-common.ps1), a made-up public key, a
# stack parameters file and a regions file the case writes, and the home's throwaway CA. The stand-in `aws` answers
# the read of agentspace-shared from keys of its own, one a region when a case gives one, and with none as AWS answers
# for a stack that is not there. Every `cloudformation deploy` argument is compared exactly, in order. Every ID in it
# is made up, in AWS's shapes, and built from parts so that no line holds one whole.
#
# Cases:
#   A  `deploy` of a stack it creates, on each of the three platforms: one read of agentspace-shared, in the region
#      the stack is made in, after the image's and before the first record write, then both parameters after the
#      image and the platform's own and before InstanceType, and no line of it.
#   B  Each of the five reasons agentspace-shared cannot be used: its exact line, neither parameter, and the run's end
#      as it was; a lost sign-in there; the same under a provisioning run, whose log gets the line.
#   C  A stack `deploy` updates: no read and neither parameter.
#   D  A stack parameters file that names either parameter.
#   E  `shared`: the stack made, brought up to date, each refusal with no call after it, its command line and help.
#   F  `retire`, which names agentspace-shared in no call.
# No line any run prints holds a VPC's ID, a security group's, a shared profile's name or an ARN.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. A failure reason never quotes the program's output.
#
# Plants (conformance/operator/plants/README.md, "The v1.19 shared stack plants"): sh2-other-regions-stack,
# sh3-missing-fails-the-run and sh4-update-reads-shared. sh1-wider-shared-role is a crate test's.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-shared-stack.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'
$signIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$hostTemplate = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace\.yaml$'
$sharedTemplate = 're:\\\.agentspace\\operator\\[0-9a-f]{32}\\agentspace-shared\.yaml$'
$sharedKey = 'cloudformation describe-stacks agentspace-shared'

# ---- Made-up identifiers, in AWS's shapes, built from parts so that no line holds one whole ----
function New-ShId([string]$Prefix, [string]$Tail) { $Prefix + '-' + $Tail }
function New-ShProfile([string]$System, [string]$Tail) { "agentspace-shared-${System}InstanceProfile-$Tail" }
$vpcFile = New-ShId 'vpc' '0a0a0a0a0a0a0a0af'
$vpcEast2 = New-ShId 'vpc' '0a0a0a0a0a0a0a0a2'
$vpcEast1 = New-ShId 'vpc' '0a0a0a0a0a0a0a0a1'
$vpcOther = New-ShId 'vpc' '0a0a0a0a0a0a0a0a9'
$subnetEast1 = New-ShId 'subnet' '0b0b0b0b0b0b0b0a1'
$subnetEast2 = New-ShId 'subnet' '0b0b0b0b0b0b0b0a2'
# What us-east-2's shared stack holds, and us-east-1's, each with values of its own.
$east2 = @{ Linux = (New-ShProfile 'Linux' 'Aa1Bb2Cc3Dd4'); Windows = (New-ShProfile 'Windows' 'Ee5Ff6Gg7Hh8'); Group = (New-ShId 'sg' '0123456789abcdef0') }
$east1 = @{ Linux = (New-ShProfile 'Linux' 'Ii9Jj0Kk1Ll2'); Windows = (New-ShProfile 'Windows' 'Mm3Nn4Oo5Pp6'); Group = (New-ShId 'sg' '0fedcba9876543210') }

# A describe-stacks answer of agentspace-shared. $Outputs is a list of pairs, a key and a value, in order; a key may
# be there twice. $Status is put in as it is, and left out when $NoStatus. $Parameters is a list of pairs too.
function New-SharedDoc {
  param([object[]]$Outputs = @(), $Status = 'CREATE_COMPLETE', [switch]$NoStatus, [object[]]$Parameters = $null)
  $stack = [ordered]@{ StackName = 'agentspace-shared' }
  if (-not $NoStatus) { $stack.StackStatus = $Status }
  $stack.Outputs = @(foreach ($o in $Outputs) { [ordered]@{ OutputKey = $o[0]; OutputValue = $o[1] } })
  if ($null -ne $Parameters) { $stack.Parameters = @(foreach ($q in $Parameters) { [ordered]@{ ParameterKey = $q[0]; ParameterValue = $q[1] } }) }
  ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ Stacks = @($stack) })
}
# The four outputs, of the values given.
function Get-SharedOutputs([hashtable]$Values, [string]$Vpc) {
  @(@('LinuxInstanceProfile', $Values.Linux), @('WindowsInstanceProfile', $Values.Windows), @('SecurityGroup', $Values.Group), @('VpcId', $Vpc))
}
function New-SharedStep([hashtable]$Values, [string]$Vpc, $Status = 'CREATE_COMPLETE') { New-Step (New-SharedDoc -Outputs (Get-SharedOutputs $Values $Vpc) -Status $Status) }
# The four outputs of us-east-2's stack with the output of one key replaced by $With, a list of pairs (none leaves it
# out, two gives it twice).
function Get-ChangedOutputs([string]$Key, [object[]]$With) {
  $out = [System.Collections.Generic.List[object]]::new()
  foreach ($o in (Get-SharedOutputs $east2 $vpcFile)) {
    if ($o[0] -cne $Key) { $out.Add($o); continue }
    foreach ($w in $With) { $out.Add($w) }
  }
  , $out.ToArray()
}

function Get-NotUsableLine([string]$Reason) { "This host's stack makes its own role and security group, about 2 minutes longer: $Reason." }
function Get-DoesNotExist([string]$Stack) { "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $Stack does not exist" }

# The number of places a text holds an ID's shape, a shared profile's name or an ARN.
function Get-ShIdHits([string]$Text) {
  if (-not $Text) { return 0 }
  ([regex]::Matches($Text, '(?i)\b(vpc|subnet|sg)-[0-9a-f]{7,}|agentspace-shared-[A-Za-z0-9]|\barn:aws')).Count
}
$noIds = {
  param($run, $started)
  if ((Get-ShIdHits $run.Stderr) -gt 0 -or (Get-ShIdHits $run.Stdout) -gt 0) { 'A line the operator printed holds an ID, a shared profile''s name or an ARN' }
}

# ---- regions.json, in its form (docs/state.md, The regions file) ----
function Set-ShRegions([string]$Current, [object[]]$Networks) {
  $nets = @(foreach ($n in $Networks) { [ordered]@{ region = $n.Region; vpc = $n.Vpc; subnets = @([ordered]@{ zone = $n.Zone; subnet = $n.Subnet }) } })
  $text = ConvertTo-Json -Compress -Depth 8 -InputObject ([ordered]@{ version = 0; current = $Current; networks = $nets })
  Set-ShRegionsText ($text + "`n")
}
function Set-ShRegionsText([string]$Text) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path (Join-Path $script:Fx.Agentspace 'regions.json')), $Text)
}
# Reset-HostCase leaves regions.json where a case put it, so each case removes it before it seeds its own.
function Remove-ShRegions { Remove-HomePath (Join-Path $script:Fx.Agentspace 'regions.json') }
$netEast1 = @{ Region = 'us-east-1'; Vpc = $vpcEast1; Zone = 'us-east-1a'; Subnet = $subnetEast1 }
$netEast2 = @{ Region = 'us-east-2'; Vpc = $vpcEast2; Zone = 'us-east-2a'; Subnet = $subnetEast2 }

# The types a creation on linux/arm64 asks the zones for (docs/operator.md, Where a new host goes).
$armLadder = @('c9g', 'm9g', 'r9g' | ForEach-Object { $f = $_; 'large', 'xlarge', '2xlarge', '4xlarge', '8xlarge', '16xlarge' | ForEach-Object { "$f.$_" } })

Invoke-HostFile -FileName 'test-shared-stack.ps1' -Body {
  param($fx)
  $ca = ([IO.File]::ReadAllText((Join-Path $fx.CaDir 'agentspace_ca.pub')).Trim() -split '\s+')[0..1] -join ' '
  $key = $fx.PubKey
  $image = $script:StandInImage
  $armParameter = $script:ArmImageParameter
  $amdParameter = $armParameter -creplace '/arm64/', '/amd64/'
  $winParameter = '/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base'

  # One of each platform: its stack, its image's parameter, the parameters its new stack takes after the image, its
  # new stack's type, and which of the shared profiles it takes.
  $platforms = [ordered]@{
    'linux/arm64' = @{ Stack = 'agentspace-host-agentspace'; Parameter = $armParameter; Extra = @(); Type = ''; System = 'Linux' }
    'linux/amd64' = @{ Stack = 'agentspace-linux-amd64-host-agentspace'; Parameter = $amdParameter; Extra = @(); Type = 'm8a.xlarge'; System = 'Linux' }
    'windows/amd64' = @{ Stack = 'agentspace-windows-amd64-host-agentspace'; Parameter = $winParameter; Extra = @('RootVolumeGiB=100', 'HostOs=windows'); Type = 'm8a.4xlarge'; System = 'Windows' }
  }
  $stack = $platforms['linux/arm64'].Stack
  $noInstanceId = "agentspace: Stack '$stack' has no InstanceId output."
  $deploying = "Deploying stack '$stack' in us-east-2..."
  $absent = New-Step '' (Get-DoesNotExist $stack) 254
  $noOutput = New-Step (New-StackDoc -StackName $stack)

  # The record of a host not yet made, holding what a full run leaves (full_run_at and fingerprint), which step 4 of
  # every deploy removes before cloudformation deploy, so that the registry shows whether a call came before that write.
  function Get-ShRecord([string]$Platform = 'linux/arm64') {
    $f = $platforms[$Platform]
    $member = if ($Platform -ceq 'linux/arm64') { '' } else { '"platform":"' + $Platform + '",' }
    $zero = '0' * 64
    $print = '{"system":"' + $zero + '","ca":"SHA256:' + ('A' * 43) + '","claude_md":"absent","localswim":"absent","operator":"' + $zero + '"}'
    '{"project":"agentspace",' + $member + '"stack":"' + $f.Stack + '","state":"creating","instance_type":"m9g.xlarge","last_attempt_at":"2026-01-01T00:00:00Z","full_run_at":"2026-01-01T00:00:00Z","fingerprint":' + $print + '}'
  }
  # A host whose stack does not exist (or is $First), with the file's VPC in the made-up shape, and the answer of the
  # read of agentspace-shared when a case gives one.
  function Set-ShHost {
    param([string]$Platform = 'linux/arm64', $Shared = $null, $First = $null, [hashtable]$More = @{})
    $s = $platforms[$Platform].Stack
    Remove-ShRegions
    Set-HostsRecords @((New-BoxRecord), (Get-ShRecord $Platform))
    Set-ParamsFile ('{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE","VpcId":"' + $vpcFile + '"}}')
    $f = if ($null -ne $First) { $First } else { New-Step '' (Get-DoesNotExist $s) 254 }
    $answers = @{ "cloudformation describe-stacks $s" = @($f, (New-Step (New-StackDoc -StackName $s))) }
    if ($null -ne $Shared) { $answers[$sharedKey] = @($Shared) }
    Set-AwsScenario (Merge-Scenario $answers $More)
  }
  function Get-ShDeployCall([string]$Stack, [string[]]$Overrides = @(), [string]$Region = 'us-east-2') {
    $a = @('cloudformation', 'deploy', '--region', $Region, '--stack-name', $Stack, '--template-file', $hostTemplate,
      '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', "project=$Stack")
    if ($Overrides.Count -gt 0) { $a += '--parameter-overrides'; $a += $Overrides }
    , $a
  }
  # A creation's overrides, with the shared two in their place when $Shared names the values.
  function Get-ShOverrides([string]$Platform = 'linux/arm64', $Shared = $null, [string]$Type = $null, [string]$Subnet = 'SUBNET_VALUE', [string]$Vpc = $vpcFile) {
    $f = $platforms[$Platform]
    $o = @("SshPublicKey=$key", "SubnetId=$Subnet", "VpcId=$Vpc", "HostName=$($f.Stack)", "CaPublicKey=$ca", "ImageId=$image") + @($f.Extra)
    if ($null -ne $Shared) { $o += "SharedInstanceProfile=$($Shared[$f.System])"; $o += "SharedSecurityGroup=$($Shared.Group)" }
    $t = if ($Type) { $Type } else { $f.Type }
    if ($t) { $o += "InstanceType=$t" }
    , $o
  }
  # The calls of a creation with no network listed, in order: the existence check, the image, agentspace-shared, the
  # deploy and step 5's read.
  function Get-ShRun([string]$Platform = 'linux/arm64', $Shared = $null, [string]$Type = $null) {
    $f = $platforms[$Platform]
    @((Get-CallStack $f.Stack), (Get-CallGetParameter $f.Parameter), (Get-CallShared), (Get-ShDeployCall $f.Stack (Get-ShOverrides $Platform $Shared $Type)), (Get-CallStack $f.Stack))
  }
  # The read of agentspace-shared came before step 4's write of the record, which had been made by the deploy.
  $readBeforeWrite = {
    $calls = @(Get-AwsCalls)
    $read = @($calls | Where-Object { $_.a -ccontains 'agentspace-shared' })
    $dep = @($calls | Where-Object { $_.Text -like 'cloudformation deploy*' })
    if ($read.Count -ne 1 -or $dep.Count -ne 1) { return 'There is not one read of agentspace-shared and one cloudformation deploy' }
    if ([string]$read[0].hosts -cne [string]$calls[0].hosts) { 'hosts.json had already been written at the read of agentspace-shared' }
    if ([string]$dep[0].hosts -ceq [string]$calls[0].hosts) { 'hosts.json had not been written by cloudformation deploy, so the order shows nothing' }
  }

  # ============ A. A stack deploy creates, with a usable agentspace-shared ============
  $a = 'operator.md#what-a-new-host-shares'
  foreach ($platform in $platforms.Keys) {
    $pl = $platform
    $f = $platforms[$pl]
    $shPlant = if ($pl -ceq 'linux/arm64') { '(no plant: none of the story''s plants keeps a usable stack from a new host)' } else { '(no plant: none of the story''s plants edits the platform''s profile)' }
    Test-HostCase "${a}: a new $pl host's stack is given the region's $($f.System) instance profile and security group, after the image and the platform's own parameters and before InstanceType, after one read of agentspace-shared that follows the image's, with no line of it $shPlant" @('deploy', '-Host', 'agentspace', '-Platform', $pl) @{
      Exit = 1; Stderr = (Join-Lines @("Deploying stack '$($f.Stack)' in us-east-2...", "agentspace: Stack '$($f.Stack)' has no InstanceId output."))
      Calls = (Get-ShRun $pl $east2)
      Check = { param($run, $started) & $noIds $run $started; & $readBeforeWrite } } -Setup {
      Set-ShHost -Platform $pl -Shared (New-SharedStep $east2 $vpcFile)
    }
  }
  Test-HostCase "${a}: deploy -InstanceType of a new host passes the shared two before InstanceType, which stays last (no plant: none of the story's plants moves the parameters)" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge') @{
    Exit = 1; Calls = (Get-ShRun 'linux/arm64' $east2 'm9g.2xlarge'); Check = $noIds } -Setup { Set-ShHost -Shared (New-SharedStep $east2 $vpcFile) }
  foreach ($status in 'UPDATE_COMPLETE', 'UPDATE_ROLLBACK_COMPLETE') {
    $st = $status
    Test-HostCase "${a}: an agentspace-shared in $st is used (no plant: none of the story's plants edits the statuses)" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId)); Calls = (Get-ShRun 'linux/arm64' $east2); Check = $noIds } -Setup {
      Set-ShHost -Shared (New-SharedStep $east2 $vpcFile $st)
    }
  }
  Test-HostCase "${a}: a host's stack in REVIEW_IN_PROGRESS is a creation, so it reads agentspace-shared and passes both (no plant: none of the story's plants edits the create path)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Calls = (Get-ShRun 'linux/arm64' $east2); Check = $noIds } -Setup {
    Set-ShHost -Shared (New-SharedStep $east2 $vpcFile) -First (New-Step (New-StackDoc -StackName $stack -Status 'REVIEW_IN_PROGRESS'))
  }
  $edges = @(
    @('a security group of 8 hex digits', @{ Linux = $east2.Linux; Windows = $east2.Windows; Group = (New-ShId 'sg' '0123abcd') }),
    @('a security group of 17 hex digits', @{ Linux = $east2.Linux; Windows = $east2.Windows; Group = (New-ShId 'sg' '0123456789abcdef0') }),
    @('a profile name of 110 characters after agentspace-shared-', @{ Linux = ('agentspace-shared-' + ('a' * 110)); Windows = $east2.Windows; Group = $east2.Group })
  )
  foreach ($edge in $edges) {
    $what = $edge[0]; $v = $edge[1]
    Test-HostCase "${a}: $what is of its form, and is passed (no plant: the forms are the crate's tests')" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Calls = (Get-ShRun 'linux/arm64' $v); Stderr = (Join-Lines @($deploying, $noInstanceId)) } -Setup { Set-ShHost -Shared (New-SharedStep $v $vpcFile) }
  }
  Test-HostCase "${a}: deploy -Quiet of a new host passes both and prints the failure alone (no plant: none of the story's plants prints a line for a usable stack)" @('deploy', '-Host', 'agentspace', '-Quiet') @{
    Exit = 1; Stderr = "$noInstanceId`n"; Calls = (Get-ShRun 'linux/arm64' $east2) } -Setup { Set-ShHost -Shared (New-SharedStep $east2 $vpcFile) }
  Test-HostCase "${a}: an image read that fails ends deploy with no read of agentspace-shared, which comes after it (no plant: none of the story's plants moves the read before the image's)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = "agentspace: An error occurred (AccessDenied) when calling the GetParameter operation: not allowed`n"
    Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter)) } -Setup {
    Set-ShHost -Shared (New-SharedStep $east2 $vpcFile) -More @{ 'ssm get-parameter' = @(New-Step '' 'An error occurred (AccessDenied) when calling the GetParameter operation: not allowed' 254) }
  }

  # ---- Another current region: its own shared stack, read there ----
  $offerings = ConvertTo-Json -Compress -Depth 6 -InputObject ([ordered]@{ InstanceTypeOfferings = @($armLadder | ForEach-Object { [ordered]@{ InstanceType = $_; LocationType = 'availability-zone'; Location = 'us-east-1a' } }) })
  $regionRun = @(
    (Get-CallStack $stack),
    "ec2 describe-instance-type-offerings --region us-east-1 --output json --location-type availability-zone --filters Name=instance-type,Values=$($armLadder -join ',')",
    'ec2 describe-instances --region us-east-1 --output json --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped',
    "ssm get-parameter --region us-east-1 --output json --name $armParameter",
    (Get-CallShared 'us-east-1'),
    (Get-ShDeployCall $stack (Get-ShOverrides 'linux/arm64' $east1 -Subnet $subnetEast1 -Vpc $vpcEast1) 'us-east-1'),
    (Get-CallStack $stack 'us-east-1'))
  Test-HostCase "${a}: with us-east-1 the current region, a new host reads us-east-1's agentspace-shared and is given its values, never us-east-2's, which is usable too (plant sh2-other-regions-stack)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = (Join-Lines @("Deploying stack '$stack' in us-east-1...", $noInstanceId)); Calls = $regionRun; Check = $noIds } -Setup {
    Set-ShHost -More @{
      "$sharedKey us-east-1" = @(New-SharedStep $east1 $vpcEast1)
      "$sharedKey us-east-2" = @(New-SharedStep $east2 $vpcEast2)
      'ec2 describe-instance-type-offerings' = @(New-Step $offerings)
      'ec2 describe-instances' = @(New-Step '{"Reservations":[]}')
    }
    Set-ShRegions 'us-east-1' @($netEast2, $netEast1)
  }

  # ============ B. A shared stack that cannot be used: its line, neither parameter, and the run as it was ============
  $plain = Get-ShRun 'linux/arm64'
  function Test-Unusable {
    param([string]$What, $Shared, [string]$Reason, [string]$Tag, [string[]]$Not = @(), [string]$Platform = 'linux/arm64')
    $f = $platforms[$Platform]
    $line = Get-NotUsableLine $Reason
    $expect = @{
      Exit = 1; Stderr = (Join-Lines @($line, "Deploying stack '$($f.Stack)' in us-east-2...", "agentspace: Stack '$($f.Stack)' has no InstanceId output."))
      Calls = (Get-ShRun $Platform); Check = $noIds
    }
    if ($Not.Count -gt 0) { $expect['StderrNot'] = $Not }
    Test-HostCase "${a}: ${What}: deploy says '$Reason', passes neither parameter and goes on as before $Tag" @('deploy', '-Host', 'agentspace', '-Platform', $Platform) $expect -Setup {
      Set-ShHost -Platform $Platform -Shared $Shared
    }
  }
  $noStack = "us-east-2 has no stack agentspace-shared; 'agentspace-operator shared -Region us-east-2' makes one"
  Test-Unusable 'a region with no agentspace-shared' $null $noStack '(plant sh3-missing-fails-the-run)'
  Test-Unusable 'a failure whose text holds does not exist in capitals' (New-Step '' 'AN ERROR OCCURRED: STACK WITH ID agentspace-shared DOES NOT EXIST' 254) $noStack '(plant sh3-missing-fails-the-run)'
  $unread = 'agentspace-shared in us-east-2 could not be read'
  Test-Unusable 'a read that AWS refuses, whose text is not shown' (New-Step '' 'An error occurred (AccessDenied) when calling the DescribeStacks operation: conformance-marker is not authorized' 254) $unread '(no plant: none of the story''s plants edits a failed read)' -Not @('conformance-marker', 'AccessDenied')
  Test-Unusable 'an answer with no StackStatus' (New-Step (New-SharedDoc -Outputs (Get-SharedOutputs $east2 $vpcFile) -NoStatus)) $unread '(no plant: none of the story''s plants edits the reading of the answer)'
  Test-Unusable 'a StackStatus that is not a string' (New-Step (New-SharedDoc -Outputs (Get-SharedOutputs $east2 $vpcFile) -Status 5)) $unread '(no plant: none of the story''s plants edits the reading of the answer)'
  Test-Unusable 'an answer with no stack in it' (New-Step '{"Stacks":[]}') $unread '(no plant: none of the story''s plants edits the reading of the answer)'
  Test-Unusable 'an answer that is not JSON' (New-Step 'conformance-marker not json') $unread '(no plant: none of the story''s plants edits the reading of the answer)' -Not @('conformance-marker')
  foreach ($status in 'CREATE_IN_PROGRESS', 'UPDATE_IN_PROGRESS', 'REVIEW_IN_PROGRESS', 'ROLLBACK_COMPLETE', 'UPDATE_ROLLBACK_FAILED', 'IMPORT_COMPLETE', 'UPDATE_COMPLETE_CLEANUP_IN_PROGRESS') {
    Test-Unusable "an agentspace-shared in $status" (New-SharedStep $east2 $vpcFile $status) "agentspace-shared in us-east-2 is $status" '(no plant: none of the story''s plants edits the statuses)'
  }
  Test-Unusable 'a status that holds a control character, written as ?' (New-SharedStep $east2 $vpcFile ('CREATE_' + [char]10 + 'COMPLETE')) 'agentspace-shared in us-east-2 is CREATE_?COMPLETE' '(no plant: none of the story''s plants edits the statuses)'
  Test-Unusable 'a status that is not usable, though its outputs are not there either' (New-Step (New-SharedDoc -Status 'CREATE_FAILED')) 'agentspace-shared in us-east-2 is CREATE_FAILED' '(no plant: none of the story''s plants edits the order of the reasons)'

  $formTag = '(no plant: the forms are the crate''s tests'')'
  function Get-OutputsReason([int]$K) { "$K of the 4 outputs of agentspace-shared in us-east-2 are missing or not of their form" }
  foreach ($output in 'LinuxInstanceProfile', 'WindowsInstanceProfile', 'SecurityGroup', 'VpcId') {
    Test-Unusable "no $output output" (New-Step (New-SharedDoc -Outputs (Get-ChangedOutputs $output @()))) (Get-OutputsReason 1) $formTag
  }
  Test-Unusable 'no outputs at all' (New-Step (New-SharedDoc)) (Get-OutputsReason 4) $formTag
  $bad = @(
    @('the LinuxInstanceProfile output twice', 'LinuxInstanceProfile', @(@('LinuxInstanceProfile', $east2.Linux), @('LinuxInstanceProfile', $east2.Linux))),
    @('a profile name without agentspace-shared-', 'LinuxInstanceProfile', @(, @('LinuxInstanceProfile', 'agentspace-host-InstanceProfile-Aa1'))),
    @('a profile name of agentspace-shared- alone', 'LinuxInstanceProfile', @(, @('LinuxInstanceProfile', 'agentspace-shared-'))),
    @('a profile name of 111 characters after agentspace-shared-', 'LinuxInstanceProfile', @(, @('LinuxInstanceProfile', ('agentspace-shared-' + ('a' * 111))))),
    @('a profile name with an underscore', 'LinuxInstanceProfile', @(, @('LinuxInstanceProfile', 'agentspace-shared-a_b'))),
    @('a profile name with a line break after it', 'LinuxInstanceProfile', @(, @('LinuxInstanceProfile', ($east2.Linux + "`n")))),
    @('a security group of 7 hex digits', 'SecurityGroup', @(, @('SecurityGroup', (New-ShId 'sg' '0123abc')))),
    @('a security group of 18 hex digits', 'SecurityGroup', @(, @('SecurityGroup', (New-ShId 'sg' '0123456789abcdef01')))),
    @('a security group in capitals', 'SecurityGroup', @(, @('SecurityGroup', (New-ShId 'sg' '0123456789ABCDEF0')))),
    @('a security group with a line break after it', 'SecurityGroup', @(, @('SecurityGroup', ($east2.Group + "`n")))),
    @('a VpcId that is no VPC''s, which counts as an output not of its form and not as another VPC', 'VpcId', @(, @('VpcId', 'not-a-vpc')))
  )
  foreach ($b in $bad) {
    Test-Unusable $b[0] (New-Step (New-SharedDoc -Outputs (Get-ChangedOutputs $b[1] $b[2]))) (Get-OutputsReason 1) $formTag
  }
  Test-Unusable 'a bad Windows profile on a linux host, so that neither parameter is passed alone' (New-Step (New-SharedDoc -Outputs (Get-ChangedOutputs 'WindowsInstanceProfile' @()))) (Get-OutputsReason 1) $formTag
  Test-Unusable 'a bad Linux profile on a Windows host, so that neither parameter is passed alone' (New-Step (New-SharedDoc -Outputs (Get-ChangedOutputs 'LinuxInstanceProfile' @()))) (Get-OutputsReason 1) $formTag -Platform 'windows/amd64'
  Test-Unusable 'a missing output of a stack made for another VPC, the outputs'' reason coming first' (New-Step (New-SharedDoc -Outputs @(@('LinuxInstanceProfile', $east2.Linux), @('WindowsInstanceProfile', $east2.Windows), @('VpcId', $vpcOther)))) (Get-OutputsReason 1) $formTag
  Test-Unusable 'an agentspace-shared made for another VPC than the host''s' (New-SharedStep $east2 $vpcOther) 'agentspace-shared in us-east-2 is for another VPC' '(no plant: none of the story''s plants edits the VPC''s comparison)'

  Test-HostCase "${a}: -Quiet prints no line for a shared stack that cannot be used (no plant: none of the story's plants edits the progress line)" @('deploy', '-Host', 'agentspace', '-Quiet') @{
    Exit = 1; Stderr = "$noInstanceId`n"; Calls = $plain } -Setup { Set-ShHost }
  Test-HostCase "${a}: a lost sign-in at the read of agentspace-shared ends deploy there with the sign-in message, before cloudformation deploy and before any write (no plant: none of the story's plants edits a lost sign-in)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = "$signIn`n"; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared))
    Check = { param($run, $started) if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes @((New-BoxRecord), (Get-ShRecord))))) { 'hosts.json was changed' } } } -Setup {
    Set-ShHost -Shared (New-Step '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255)
  }

  # ---- Under a provisioning run, whose log gets the line, as `deploy unshared reason=<line>` ----
  function Set-ShProvision($Shared) {
    Set-ShHost -Shared $Shared
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $fx.H -Path (Join-Path $fx.Agentspace 'projects.json')), '{"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20"}]}' + "`n")
  }
  # The run's log, its lines; and each line as `<step> <outcome>`, joined by commas.
  function Get-ShLog {
    $path = (Get-HostFiles 'agentspace').Log
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return , @() }
    , @([IO.File]::ReadAllText($path) -split "`n" | Where-Object { $_ -ne '' })
  }
  function Get-ShShape([string[]]$Lines) { @($Lines | ForEach-Object { ($_ -split ' ')[1..2] -join ' ' }) -join ',' }
  $provisionRun = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-ShDeployCall $stack (Get-ShOverrides)), (Get-CallStack $stack))
  $line = Get-NotUsableLine $noStack
  Test-HostCase "${a}: a provisioning run with no agentspace-shared writes deploy unshared with the line into its log, once and before the deploy's other lines, passes neither parameter and ends as before, its deploy failed (plant sh3-missing-fails-the-run)" @('provision', '-Host', 'agentspace') @{
    Exit = 1; Calls = $provisionRun
    Check = { param($run, $started)
      & $noIds $run $started
      $log = Get-ShLog
      if ((Get-ShShape $log) -cne 'run begun,deploy unshared,deploy failed') { "The log's lines are not 'run begun', 'deploy unshared', then 'deploy failed'" }
      elseif (-not $log[1].EndsWith(" deploy unshared reason=$line", [StringComparison]::Ordinal)) { 'The deploy unshared line does not end reason=<the line>' }
      if ((Get-ShIdHits ($log -join "`n")) -gt 0) { 'The log holds an ID, a shared profile''s name or an ARN' } } } -Setup { Set-ShProvision $null }
  Test-HostCase "${a}: a provisioning run with a usable agentspace-shared gives the new stack both, and its log says nothing of it (no plant: none of the story's plants keeps a usable stack from a run)" @('provision', '-Host', 'agentspace') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-CallGetParameter $armParameter), (Get-CallShared), (Get-ShDeployCall $stack (Get-ShOverrides 'linux/arm64' $east2)), (Get-CallStack $stack))
    Check = { param($run, $started)
      $log = Get-ShLog
      if ((Get-ShShape $log) -cne 'run begun,deploy failed') { "The log's lines are not 'run begun', then 'deploy failed'" }
      if (@($log | Where-Object { $_.Contains('agentspace-shared') -or $_.Contains('security group') }).Count -ne 0) { 'The log says something of agentspace-shared' }
      if ((Get-ShIdHits ($log -join "`n")) -gt 0) { 'The log holds an ID, a shared profile''s name or an ARN' } } } -Setup { Set-ShProvision (New-SharedStep $east2 $vpcFile) }

  # ============ C. A stack deploy updates: no read, and neither parameter ============
  $updated = @((Get-CallStack $stack), (Get-ShDeployCall $stack), (Get-CallStack $stack))
  foreach ($status in 'CREATE_COMPLETE', 'UPDATE_COMPLETE', 'UPDATE_ROLLBACK_COMPLETE') {
    $st = $status
    Test-HostCase "${a}: a host's stack in $st is updated with no read of agentspace-shared and no parameter, though the region's is usable, so the host keeps what it has (plant sh4-update-reads-shared)" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId)); Calls = $updated } -Setup {
      Set-ShHost -Shared (New-SharedStep $east2 $vpcFile) -First (New-Step (New-StackDoc -StackName $stack -Status $st))
    }
  }
  Test-HostCase "${a}: an update with -InstanceType passes InstanceType alone, with no read of agentspace-shared (plant sh4-update-reads-shared)" @('deploy', '-Host', 'agentspace', '-InstanceType', 'm9g.2xlarge') @{
    Exit = 1; Calls = @((Get-CallStack $stack), (Get-ShDeployCall $stack @('InstanceType=m9g.2xlarge')), (Get-CallStack $stack)) } -Setup {
    Set-ShHost -Shared (New-SharedStep $east2 $vpcFile) -First (New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE'))
  }
  Test-HostCase "${a}: an update in a region with no agentspace-shared says nothing of it (plant sh4-update-reads-shared)" @('deploy', '-Host', 'agentspace') @{
    Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId)); Calls = $updated } -Setup {
    Set-ShHost -First (New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE'))
  }

  # ============ D. A stack parameters file that names either parameter ============
  $d = 'operator.md#deploy'
  foreach ($member in 'SharedInstanceProfile', 'SharedSecurityGroup') {
    $mem = $member
    $members = '{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE","VpcId":"' + $vpcFile + '","' + $mem + '":"x"}}'
    Test-HostCase "${d}: a stack parameters file that names $mem is not valid for a new host's stack, before the image read, the read of agentspace-shared and any write (no plant: none of the story's plants edits the file's check)" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Calls = @(Get-CallStack $stack)
      Check = { param($run, $started)
        $m = [regex]::Match($run.Stderr.TrimEnd("`n"), '^agentspace: (.+) is not a valid stack parameters file: (.+)\.$')
        if (-not $m.Success) { return 'Stderr is not agentspace: <path> is not a valid stack parameters file: <reason>.' }
        if ($m.Groups[2].Value -cne "it names the parameter $mem, which deploy sets itself for a host") { 'The reason is not the spec''s' }
        if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes @((New-BoxRecord), (Get-ShRecord))))) { 'hosts.json was changed' } } } -Setup {
      Set-ShHost
      Set-ParamsFile $members
    }
    Test-HostCase "${d}: a stack parameters file that names $mem is not read for a host's stack that exists, so it is not refused (no plant: none of the story's plants edits the file's check)" @('deploy', '-Host', 'agentspace') @{
      Exit = 1; Calls = $updated } -Setup {
      Set-ShHost -First (New-Step (New-StackDoc -StackName $stack -Status 'UPDATE_COMPLETE'))
      Set-ParamsFile $members
    }
  }

  # ============ E. shared ============
  $e = 'operator.md#shared'
  $sharedNoPlant = '(no plant: none of the story''s plants edits shared)'
  function Get-SharedDeployCall([string]$Region, [string]$Vpc) {
    , @('cloudformation', 'deploy', '--region', $Region, '--stack-name', 'agentspace-shared', '--template-file', $sharedTemplate,
      '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', 'project=agentspace-shared', '--parameter-overrides', "VpcId=$Vpc")
  }
  function Get-SharedRun([string]$Region, [string]$Vpc) { @((Get-CallShared $Region), (Get-SharedDeployCall $Region $Vpc), (Get-CallShared $Region)) }
  function Get-MakingLine([string]$Region) { "Making what new hosts share in $Region..." }
  function Get-MadeLine([string]$Region) { "New hosts in $Region now share one role and instance profile a system, and one security group." }
  $noShared = New-Step '' (Get-DoesNotExist 'agentspace-shared') 254
  # An existence check's answer for a stack that is there, with the parameters given (its VpcId by default).
  function New-HeldStep([string]$Status, [object[]]$Parameters) { New-Step (New-SharedDoc -Outputs (Get-SharedOutputs $east2 $vpcFile) -Status $Status -Parameters $Parameters) }
  # A region's shared stack as the command finds it ($First) and reads it afterwards ($Then), with the file's VPC.
  function Set-ShShared {
    param($First = $null, $Then = $null, [hashtable]$More = @{}, [string]$Vpc = $vpcFile)
    Remove-ShRegions
    Set-HostsRecords @(New-BoxRecord)
    Set-ParamsFile ('{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE","VpcId":"' + $vpcFile + '"}}')
    if ($null -eq $First) { $First = $noShared }
    if ($null -eq $Then) { $Then = New-SharedStep $east2 $Vpc }
    Set-AwsScenario (Merge-Scenario @{ $sharedKey = @($First, $Then); 'cloudformation deploy' = @(New-Step "shared-deploy-marker`n") } $More)
  }
  # The command changed no host, wrote no state file and left no folder of its own.
  $nothingElse = {
    param($run, $started)
    & $noIds $run $started
    if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes @(New-BoxRecord)))) { 'hosts.json was changed' }
    if (Test-Path -LiteralPath $fx.HostsDir) { 'A hosts folder was made' }
    if (Test-Path -LiteralPath (Join-Path $fx.Agentspace 'state\leases.json')) { 'A lease state file was written' }
    if ((Test-Path -LiteralPath $fx.OperatorDir) -and @(Get-ChildItem -LiteralPath $fx.OperatorDir -Force).Count -gt 0) { 'The command''s own folder was left' }
  }
  $repoTemplate = Join-Path $PSScriptRoot '..\..\infra\agentspace-shared.yaml'
  $sharedMade = @((Get-MakingLine 'us-east-2'), (Get-MadeLine 'us-east-2'))

  Test-HostCase "${e}: shared -Region us-east-2 with no network listed makes the stack in stack-parameters.json's VPC: the existence check, one cloudformation deploy with its template, capability, tag and VpcId, and the read of its outputs, the deploy's output passed through $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
    Exit = 0; Stdout = "shared-deploy-marker`n"; Stderr = (Join-Lines $sharedMade); Calls = (Get-SharedRun 'us-east-2' $vpcFile)
    Check = { param($run, $started)
      & $nothingElse $run $started
      $dep = @(Get-AwsCalls | Where-Object { $_.Text -like 'cloudformation deploy*' })
      if ($dep.Count -ne 1 -or -not $dep[0].tpl) { return 'There is no one cloudformation deploy with a template' }
      if (-not $dep[0].tpl.exists) { 'The template did not exist when cloudformation deploy was called' }
      if ($dep[0].tpl.size -ne (Get-Item -LiteralPath $repoTemplate).Length) { 'The template is not of the size of infra/agentspace-shared.yaml' }
      if (Test-Path -LiteralPath $dep[0].tpl.path) { 'The template is still there' } } } -Setup { Set-ShShared }
  Test-HostCase "${e}: shared -Quiet prints no progress, and the deploy's output still prints $sharedNoPlant" @('shared', '-Region', 'us-east-2', '-Quiet') @{
    Exit = 0; Stdout = "shared-deploy-marker`n"; Stderr = ''; Calls = (Get-SharedRun 'us-east-2' $vpcFile) } -Setup { Set-ShShared }
  Test-HostCase "${e}: shared -Region us-east-1 makes the stack in the VPC of us-east-1's network, with every call in us-east-1, whatever the current region is $sharedNoPlant" @('shared', '-Region', 'us-east-1') @{
    Exit = 0; Stdout = "shared-deploy-marker`n"; Stderr = (Join-Lines @((Get-MakingLine 'us-east-1'), (Get-MadeLine 'us-east-1'))); Calls = (Get-SharedRun 'us-east-1' $vpcEast1); Check = $nothingElse } -Setup {
    Set-ShShared -Then (New-SharedStep $east1 $vpcEast1)
    Set-ShRegions 'us-east-2' @($netEast1)
  }
  Test-HostCase "${e}: a network listed for us-east-2 gives its VPC, not stack-parameters.json's, and that file is not read $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
    Exit = 0; Stdout = "shared-deploy-marker`n"; Calls = (Get-SharedRun 'us-east-2' $vpcEast2); Check = $nothingElse } -Setup {
    Set-ShShared -Vpc $vpcEast2
    Set-ShRegions 'us-east-2' @($netEast2)
    Remove-HomePath $fx.ParamsFile
  }
  Test-HostCase "${e}: a stack in REVIEW_IN_PROGRESS is made, with no look at its parameters $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
    Exit = 0; Stdout = "shared-deploy-marker`n"; Calls = (Get-SharedRun 'us-east-2' $vpcFile) } -Setup {
    Set-ShShared -First (New-Step (New-SharedDoc -Status 'REVIEW_IN_PROGRESS'))
  }
  foreach ($status in 'CREATE_COMPLETE', 'UPDATE_COMPLETE', 'UPDATE_ROLLBACK_COMPLETE', 'IMPORT_COMPLETE', 'IMPORT_ROLLBACK_COMPLETE') {
    $st = $status
    Test-HostCase "${e}: a stack in $st whose VpcId parameter is the region's is brought up to date $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
      Exit = 0; Stdout = "shared-deploy-marker`n"; Stderr = (Join-Lines $sharedMade); Calls = (Get-SharedRun 'us-east-2' $vpcFile); Check = $nothingElse } -Setup {
      Set-ShShared -First (New-HeldStep $st @(, @('VpcId', $vpcFile)))
    }
  }

  # ---- Each refusal, with no call after it ----
  function Test-SharedRefusal {
    param([string]$What, [string]$Line, [object[]]$Calls, [scriptblock]$Setup, [string]$Region = 'us-east-2', [string[]]$Not = @())
    $expect = @{ Exit = 1; Stderr = "$Line`n"; Calls = $Calls; Check = $nothingElse }
    if ($Not.Count -gt 0) { $expect['StderrNot'] = $Not }
    Test-HostCase "${e}: ${What} $sharedNoPlant" @('shared', '-Region', $Region) $expect -Setup $Setup
  }
  Test-SharedRefusal -What 'a region other than us-east-2 with no network listed is refused with no AWS call' -Region 'us-east-1' `
    -Line "agentspace: Region 'us-east-1' has no network; run 'agentspace-operator network -Region us-east-1' first." -Calls @() -Setup { Set-ShShared }
  Test-SharedRefusal -What 'a regions.json that is not of its form fails with the reader''s sentence and no AWS call' `
    -Line "agentspace: Nothing was made in us-east-2: The regions file is not in agentspace's form." -Calls @() -Setup { Set-ShShared; Set-ShRegionsText "not json`n" }
  Test-SharedRefusal -What 'a regions.json that cannot be read fails with the reader''s sentence and no AWS call' `
    -Line 'agentspace: Nothing was made in us-east-2: The regions file could not be read.' -Calls @() -Setup { Set-ShShared; New-HomeFolder (Join-Path $fx.Agentspace 'regions.json') }
  # stack-parameters.json's refusals are deploy's own, with the file's path in them.
  foreach ($case in @(
      @('a missing stack parameters file', '^agentspace: Missing .+stack-parameters\.json; copy infra\\stack-parameters\.example\.json and fill it in\.$', { Set-ShShared; Remove-HomePath $fx.ParamsFile }),
      @('a stack parameters file with no VpcId', '^agentspace: .+stack-parameters\.json MUST name SubnetId and VpcId for a new host''s stack\.$', { Set-ShShared; Set-ParamsFile '{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE"}}' }),
      @('a stack parameters file that names SharedSecurityGroup', '^agentspace: .+stack-parameters\.json is not a valid stack parameters file: it names the parameter SharedSecurityGroup, which deploy sets itself for a host\.$', { Set-ShShared; Set-ParamsFile ('{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE","VpcId":"' + $vpcFile + '","SharedSecurityGroup":"x"}}') })
    )) {
    $what = $case[0]; $pattern = $case[1]; $write = $case[2]
    Test-HostCase "${e}: $what fails shared as it fails deploy, with no AWS call $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
      Exit = 1; StderrLines = @("re:$pattern"); Calls = @(); Check = { param($run, $started)
        & $nothingElse $run $started
        if (@($run.Stderr -split "`n" | Where-Object { $_ -ne '' }).Count -ne 1) { 'Stderr is not one line' } } } -Setup $write
  }
  $check = @(Get-CallShared)
  Test-SharedRefusal -What 'a ROLLBACK_COMPLETE stack is refused, naming the delete and shared again' -Calls $check `
    -Line "agentspace: Stack 'agentspace-shared' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region us-east-2 --stack-name agentspace-shared', then run 'agentspace-operator shared -Region us-east-2' again." `
    -Setup { Set-ShShared -First (New-HeldStep 'ROLLBACK_COMPLETE' @(, @('VpcId', $vpcFile))) }
  foreach ($status in 'CREATE_IN_PROGRESS', 'UPDATE_IN_PROGRESS', 'DELETE_IN_PROGRESS') {
    $st = $status
    Test-SharedRefusal -What "a stack in $st is refused with the try-later message" -Calls $check `
      -Line "agentspace: Stack 'agentspace-shared' is $st; try again once that operation has finished." -Setup { Set-ShShared -First (New-HeldStep $st @(, @('VpcId', $vpcFile))) }
  }
  foreach ($status in 'DELETE_FAILED', 'UPDATE_ROLLBACK_FAILED', 'ROLLBACK_FAILED', 'CREATE_FAILED') {
    $st = $status
    Test-SharedRefusal -What "a stack in $st is refused, and no delete is named" -Calls $check -Not @('delete-stack') `
      -Line "agentspace: The stack agentspace-shared in us-east-2 is $st; shared changes nothing. Bring it to Terry." -Setup { Set-ShShared -First (New-HeldStep $st @(, @('VpcId', $vpcFile))) }
  }
  Test-SharedRefusal -What 'an existence check with no StackStatus fails' -Calls $check `
    -Line 'agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.' -Setup { Set-ShShared -First (New-Step (New-SharedDoc -NoStatus)) }
  Test-SharedRefusal -What 'an existence check that AWS refuses fails with its text' -Calls $check `
    -Line 'agentspace: An error occurred (AccessDenied) when calling the DescribeStacks operation: not authorized' `
    -Setup { Set-ShShared -First (New-Step '' 'An error occurred (AccessDenied) when calling the DescribeStacks operation: not authorized' 254) }
  Test-SharedRefusal -What 'a lost sign-in at the existence check prints the sign-in message' -Calls $check -Line $signIn `
    -Setup { Set-ShShared -First (New-Step '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255) }
  $noParameter = 'agentspace: Unexpected answer from cloudformation describe-stacks: no VpcId parameter.'
  foreach ($case in @(
      @('no Parameters at all', (New-Step (New-SharedDoc -Status 'UPDATE_COMPLETE'))),
      @('no VpcId parameter', (New-HeldStep 'UPDATE_COMPLETE' @(, @('Other', $vpcFile)))),
      @('the VpcId parameter twice', (New-HeldStep 'UPDATE_COMPLETE' @(@('VpcId', $vpcFile), @('VpcId', $vpcFile)))),
      @('a VpcId parameter that is not a string', (New-HeldStep 'UPDATE_COMPLETE' @(, @('VpcId', 5))))
    )) {
    $what = $case[0]; $step = $case[1]
    Test-SharedRefusal -What "an update of a stack with $what fails before the deploy" -Calls $check -Line $noParameter -Setup { Set-ShShared -First $step }
  }
  Test-SharedRefusal -What 'an update of a stack whose VpcId is another VPC''s fails before the deploy, since a change would replace a group hosts use' -Calls $check `
    -Line 'agentspace: The stack agentspace-shared in us-east-2 is for another VPC than new hosts are made in; shared changes nothing. Bring it to Terry.' `
    -Setup { Set-ShShared -First (New-HeldStep 'UPDATE_COMPLETE' @(, @('VpcId', $vpcOther))) }

  # ---- The deploy and the read after it ----
  $toDeploy = @((Get-CallShared), (Get-SharedDeployCall 'us-east-2' $vpcFile))
  Test-HostCase "${e}: a failed cloudformation deploy fails shared with its own line, after the deploy's output, with no read after it $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
    Exit = 1; StdoutAny = $true; Calls = $toDeploy; Check = $nothingElse
    Stderr = (Join-Lines @((Get-MakingLine 'us-east-2'), 'agentspace: The agentspace-shared stack''s deploy in us-east-2 failed; see the stack events in the console.')) } -Setup {
    Set-ShShared -More @{ 'cloudformation deploy' = @(New-Step '' '' 255) }
  }
  Test-HostCase "${e}: a lost sign-in at cloudformation deploy prints the sign-in message $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
    Exit = 1; StdoutAny = $true; Calls = $toDeploy; Check = $nothingElse; StderrLines = @((Get-MakingLine 'us-east-2'), $signIn) } -Setup {
    # The AWS CLI's text, which passes through, ends with a line feed, so that the operator's line starts one of its own.
    Set-ShShared -More @{ 'cloudformation deploy' = @(New-Step '' "Unable to locate credentials. You can configure credentials by running `"aws login`".`n" 255) }
  }
  function Test-BadOutputs([string]$What, $Then, [int]$K) {
    Test-HostCase "${e}: $What after the deploy fails shared, with no line saying the hosts now share $sharedNoPlant" @('shared', '-Region', 'us-east-2') @{
      Exit = 1; StdoutAny = $true; Calls = (Get-SharedRun 'us-east-2' $vpcFile); Check = $nothingElse
      Stderr = (Join-Lines @((Get-MakingLine 'us-east-2'), "agentspace: Unexpected answer from cloudformation describe-stacks: $K of the 4 outputs of agentspace-shared are missing or not of their form.")) } -Setup {
      Set-ShShared -Then $Then
    }
  }
  Test-BadOutputs 'a missing SecurityGroup output' (New-Step (New-SharedDoc -Outputs (Get-ChangedOutputs 'SecurityGroup' @()))) 1
  Test-BadOutputs 'a profile name not of its form' (New-Step (New-SharedDoc -Outputs (Get-ChangedOutputs 'LinuxInstanceProfile' @(, @('LinuxInstanceProfile', 'other'))))) 1
  Test-BadOutputs 'a VpcId output that is not the region''s VPC' (New-SharedStep $east2 $vpcOther) 1
  Test-BadOutputs 'a stack with no outputs' (New-Step (New-SharedDoc)) 4

  # ---- The command line and help ----
  $c = 'operator.md#command-line'
  Test-HostCase "${c}: shared with no -Region is refused with no AWS call $sharedNoPlant" @('shared') @{
    Exit = 1; Stderr = "agentspace: shared needs -Region <region>.`n"; Calls = @() } -Setup { Set-ShShared }
  foreach ($case in @(
      @(@('-Host', 'agentspace'), '-Host'), @(@('-Platform', 'linux/arm64'), '-Platform'), @(@('-All'), '-All'), @(@('-GiB', '2'), '-GiB'),
      @(@('-Alias', 'x'), '-Alias'), @(@('-InstanceType', 'm9g.large'), '-InstanceType'), @(@('-Set', 'us-east-2'), '-Set'), @(@('-Add', 'D'), '-Add')
    )) {
    $extra = $case[0]; $name = $case[1]
    Test-HostCase "${c}: shared given $name is refused by name, with no AWS call $sharedNoPlant" (@('shared', '-Region', 'us-east-2') + $extra) @{
      Exit = 1; Stderr = "agentspace: $name does not apply to shared.`n"; Calls = @() } -Setup { Set-ShShared }
  }
  Test-HostCase "${c}: SHARED is matched without regard to case $sharedNoPlant" @('SHARED', '-Region', 'us-east-2') @{
    Exit = 0; Stdout = "shared-deploy-marker`n"; Calls = (Get-SharedRun 'us-east-2' $vpcFile) } -Setup { Set-ShShared }
  $help = @'
Usage: agentspace-operator shared -Region <region> [-Quiet]

Makes what every new host of <region> shares, or brings it up to date: the
CloudFormation stack agentspace-shared, with an IAM role and an instance
profile for Linux hosts, the same for Windows hosts, and one security group
with no inbound rule. A new host's stack is then given them and makes its
machine and its alarm alone, about 2 minutes sooner. A host that has its own
role keeps it, and no host is changed or restarted. Safe to run again.

  -Region <region>  The region to make them in, such as us-east-2.
  -Quiet            Print no progress; the deploy's own output and failures
                    still print.

A region with no network is refused; network makes one. Without
agentspace-shared a new host gets a role and a security group of its own.
No VPC, security group or role is ever named in its own lines.

Exit codes: 0 success; 1 failure.
'@
  $helpText = ($help -replace "`r`n", "`n") + "`n"
  foreach ($line in @(@('shared', '-h'), @('shared', '--help'), @('-h', 'shared'))) {
    Test-HostCase "operator.md#shared: $($line -join ' ') prints shared's help on stdout, exit 0, with no AWS call $sharedNoPlant" $line @{
      Exit = 0; Stdout = $helpText; Stderr = ''; Calls = @() }
  }

  # ============ F. retire ============
  Test-HostCase "operator.md#retire: retire deletes the host's own stack and names agentspace-shared in no call, though the region has a usable one (no plant: none of the story's plants edits retire)" @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace') @{
    Exit = 0; Calls = 'any'
    Check = { param($run, $started)
      $calls = @(Get-AwsCalls)
      if (@($calls | Where-Object { $_.Text -cmatch 'agentspace-shared' }).Count -ne 0) { 'A call of retire names agentspace-shared' }
      $deletes = @($calls | Where-Object { $_.Text -like 'cloudformation delete-stack*' })
      if ($deletes.Count -ne 1 -or $deletes[0].a[-1] -cne $stack) { 'retire did not delete the host''s own stack, once' } } } -Setup {
    Remove-ShRegions
    Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -InstanceId $script:IdA))
    New-HomeFolder (Join-Path $fx.Agentspace 'state')
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $fx.H -Path (Join-Path $fx.Agentspace 'state\leases.json')), '{"version":0,"leases":[]}' + "`n")
    Set-AwsScenario @{
      'ec2 describe-volumes' = @(New-Step '{"Volumes":[]}')
      "cloudformation describe-stacks $stack" = @((New-Step (New-StackDoc -StackName $stack -Id $script:IdA)), (New-Step '' (Get-DoesNotExist $stack) 254))
      $sharedKey = @(New-SharedStep $east2 $vpcFile)
    }
  }
}
Exit-ConformanceRun
